package dev.androidcode.app.data.ipc

import android.net.LocalSocket
import android.net.LocalSocketAddress
import dev.androidcode.app.BuildConfig
import dev.androidcode.app.domain.gateway.PtyAttachResult
import dev.androidcode.app.proto.ClientEnvelope
import dev.androidcode.app.proto.HelloAck
import dev.androidcode.app.proto.HelloRequest
import dev.androidcode.app.proto.PtyAttachRequest
import dev.androidcode.app.proto.ServerEnvelope
import dev.androidcode.app.proto.SubscribeRequest
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import java.io.File
import java.io.FileDescriptor
import java.io.IOException
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong

/**
 * `:ui` Unix domain socket client communicating with `:core` (`core.sock`) via length-prefixed
 * Square Wire Protobuf framing, exponential-backoff auto-reconnect, `Subscribe(after_seq_id)`
 * cursor replay, and `SCM_RIGHTS` FD adoption via `LocalSocket.ancillaryFileDescriptors`.
 */
class CoreIpcClient(
    private val socketPathProvider: () -> File,
) {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.IO)
    private val writeMutex = Mutex()
    private val nextRequestId = AtomicLong(1L)
    private val started = AtomicBoolean(false)

    private val pendingResponses = ConcurrentHashMap<Long, CompletableDeferred<ServerEnvelope>>()
    private val activeSubscriptions = ConcurrentHashMap<String, Long>()

    private val _connected = MutableStateFlow(false)
    val connected: StateFlow<Boolean> = _connected.asStateFlow()

    private val _unsolicitedEvents = MutableSharedFlow<ServerEnvelope>(extraBufferCapacity = 256)
    val unsolicitedEvents: SharedFlow<ServerEnvelope> = _unsolicitedEvents.asSharedFlow()

    @Volatile
    private var controlSocket: LocalSocket? = null
    private var connectionLoopJob: Job? = null

    fun start() {
        if (!started.compareAndSet(false, true)) return
        connectionLoopJob = scope.launch {
            var backoffMs = INITIAL_BACKOFF_MS
            while (isActive && started.get()) {
                val sockFile = socketPathProvider()
                if (!sockFile.exists()) {
                    _connected.value = false
                    delay(backoffMs)
                    backoffMs = (backoffMs * 2L).coerceAtMost(MAX_BACKOFF_MS)
                    continue
                }
                try {
                    runConnectionSession(sockFile)
                    backoffMs = INITIAL_BACKOFF_MS
                } catch (_: Exception) {
                    _connected.value = false
                    failPendingRequests(IOException("IPC disconnected"))
                    delay(backoffMs)
                    backoffMs = (backoffMs * 2L).coerceAtMost(MAX_BACKOFF_MS)
                }
            }
        }
    }

    fun stop() {
        started.set(false)
        connectionLoopJob?.cancel()
        connectionLoopJob = null
        closeSocketQuietly(controlSocket)
        controlSocket = null
        _connected.value = false
        failPendingRequests(IOException("IPC client stopped"))
    }

    fun shutdown() {
        stop()
        scope.cancel()
    }

    fun trackSubscriptionCursor(sessionId: String, lastSeqId: Long) {
        activeSubscriptions.compute(sessionId) { _, existing ->
            maxOf(existing ?: 0L, lastSeqId)
        }
    }

    suspend fun request(
        timeoutMs: Long = DEFAULT_RPC_TIMEOUT_MS,
        builder: (requestId: Long) -> ClientEnvelope,
    ): Result<ServerEnvelope> = withContext(Dispatchers.IO) {
        val sock = controlSocket
        if (!_connected.value || sock == null) {
            return@withContext Result.failure(IOException("Core daemon not connected"))
        }
        val reqId = nextRequestId.getAndIncrement()
        val envelope = builder(reqId)
        val deferred = CompletableDeferred<ServerEnvelope>()
        pendingResponses[reqId] = deferred

        try {
            writeMutex.withLock {
                val activeSock = controlSocket ?: throw IOException("Socket closed")
                IpcFrameCodec.writeClientEnvelope(activeSock.outputStream, envelope)
            }
            val response = withTimeout(timeoutMs) { deferred.await() }
            val err = response.error
            if (err != null) {
                Result.failure(IOException("${err.code}: ${err.message}"))
            } else {
                Result.success(response)
            }
        } catch (ex: Exception) {
            pendingResponses.remove(reqId)
            Result.failure(ex)
        }
    }

    suspend fun subscribe(sessionId: String, afterSeqId: Long): Result<ServerEnvelope> {
        trackSubscriptionCursor(sessionId, afterSeqId)
        return request { reqId ->
            ClientEnvelope(
                request_id = reqId,
                subscribe = SubscribeRequest(
                    session_id = sessionId,
                    after_seq_id = afterSeqId,
                ),
            )
        }
    }

    /**
     * Opens a dedicated `LocalSocket` to `:core`, performs `Hello` + `PtyAttach`, and extracts the
     * transferred PTY slave/socketpair [FileDescriptor] via `LocalSocket.ancillaryFileDescriptors`.
     */
    suspend fun attachPtyWithScmRights(ptyId: String): Result<PtyAttachResult> =
        withContext(Dispatchers.IO) {
            val sockFile = socketPathProvider()
            if (!sockFile.exists()) {
                return@withContext Result.failure(IOException("Core socket unavailable"))
            }
            val sock = LocalSocket(LocalSocket.SOCKET_STREAM)
            try {
                sock.connect(
                    LocalSocketAddress(
                        sockFile.absolutePath,
                        LocalSocketAddress.Namespace.FILESYSTEM,
                    ),
                )
                sock.soTimeout = PTY_ATTACH_TIMEOUT_MS

                val helloReqId = nextRequestId.getAndIncrement()
                IpcFrameCodec.writeClientEnvelope(
                    sock.outputStream,
                    ClientEnvelope(
                        request_id = helloReqId,
                        hello = HelloRequest(
                            protocol_version = IpcFrameCodec.PROTOCOL_VERSION,
                            client_build = BuildConfig.VERSION_NAME,
                        ),
                    ),
                )
                val helloAck = IpcFrameCodec.readServerEnvelope(sock.inputStream)
                if (helloAck.hello_ack == null) {
                    throw IOException(helloAck.error?.message ?: "Hello handshake rejected")
                }

                val attachReqId = nextRequestId.getAndIncrement()
                IpcFrameCodec.writeClientEnvelope(
                    sock.outputStream,
                    ClientEnvelope(
                        request_id = attachReqId,
                        pty_attach = PtyAttachRequest(pty_id = ptyId),
                    ),
                )
                val ackEnvelope = IpcFrameCodec.readServerEnvelope(sock.inputStream)
                val ack = ackEnvelope.pty_attached
                    ?: throw IOException(ackEnvelope.error?.message ?: "Missing PtyAttachedAck")

                var receivedFd: FileDescriptor? = sock.ancillaryFileDescriptors?.firstOrNull()
                if (receivedFd == null && ack.fd_transferred_via_scm_rights) {
                    // Read the 1-byte SCM_RIGHTS carrier frame sent immediately after PtyAttachedAck
                    val marker = ByteArray(1)
                    val n = sock.inputStream.read(marker)
                    if (n > 0) {
                        receivedFd = sock.ancillaryFileDescriptors?.firstOrNull()
                    }
                }

                Result.success(
                    PtyAttachResult(
                        ptyId = ack.pty_id.ifBlank { ptyId },
                        historyReplay = ack.history_replay.toByteArray(),
                        fileDescriptor = receivedFd,
                    ),
                )
            } catch (ex: Exception) {
                Result.failure(ex)
            } finally {
                closeSocketQuietly(sock)
            }
        }

    private suspend fun runConnectionSession(sockFile: File) {
        val sock = LocalSocket(LocalSocket.SOCKET_STREAM)
        try {
            sock.connect(
                LocalSocketAddress(
                    sockFile.absolutePath,
                    LocalSocketAddress.Namespace.FILESYSTEM,
                ),
            )
            controlSocket = sock

            val helloReqId = nextRequestId.getAndIncrement()
            writeMutex.withLock {
                IpcFrameCodec.writeClientEnvelope(
                    sock.outputStream,
                    ClientEnvelope(
                        request_id = helloReqId,
                        hello = HelloRequest(
                            protocol_version = IpcFrameCodec.PROTOCOL_VERSION,
                            client_build = BuildConfig.VERSION_NAME,
                        ),
                    ),
                )
            }

            val ackEnvelope = IpcFrameCodec.readServerEnvelope(sock.inputStream)
            val helloAck: HelloAck = ackEnvelope.hello_ack
                ?: throw IOException(ackEnvelope.error?.message ?: "IncompatibleProtocol")
            if (helloAck.protocol_version != IpcFrameCodec.PROTOCOL_VERSION) {
                throw IOException("Protocol mismatch: ${helloAck.protocol_version}")
            }

            _connected.value = true

            // Re-subscribe all tracked sessions cleanly from their last committed seq_id
            for ((sessionId, lastSeq) in activeSubscriptions) {
                val reqId = nextRequestId.getAndIncrement()
                writeMutex.withLock {
                    IpcFrameCodec.writeClientEnvelope(
                        sock.outputStream,
                        ClientEnvelope(
                            request_id = reqId,
                            subscribe = SubscribeRequest(
                                session_id = sessionId,
                                after_seq_id = lastSeq,
                            ),
                        ),
                    )
                }
            }

            // Reader loop dispatching correlated responses and unsolicited events
            val input = sock.inputStream
            while (started.get()) {
                val envelope = IpcFrameCodec.readServerEnvelope(input)
                envelope.session_event?.let { ev ->
                    trackSubscriptionCursor(ev.session_id, ev.seq_id)
                }
                val reqId = envelope.request_id
                if (reqId != 0L) {
                    val waiter = pendingResponses.remove(reqId)
                    if (waiter != null) {
                        waiter.complete(envelope)
                        continue
                    }
                }
                _unsolicitedEvents.tryEmit(envelope)
            }
        } finally {
            _connected.value = false
            controlSocket = null
            closeSocketQuietly(sock)
        }
    }

    private fun failPendingRequests(cause: Throwable) {
        val keys = pendingResponses.keys.toList()
        for (key in keys) {
            pendingResponses.remove(key)?.completeExceptionally(cause)
        }
    }

    private fun closeSocketQuietly(socket: LocalSocket?) {
        try {
            socket?.close()
        } catch (_: IOException) {
            // ignore
        }
    }

    companion object {
        private const val INITIAL_BACKOFF_MS: Long = 250L
        private const val MAX_BACKOFF_MS: Long = 8_000L
        private const val DEFAULT_RPC_TIMEOUT_MS: Long = 15_000L
        private const val PTY_ATTACH_TIMEOUT_MS: Int = 8_000
    }
}
