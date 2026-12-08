package dev.androidcode.app.data.ipc

import dev.androidcode.app.proto.ClientEnvelope
import dev.androidcode.app.proto.ServerEnvelope
import java.io.EOFException
import java.io.IOException
import java.io.InputStream
import java.io.OutputStream

class IpcFramingException(message: String, cause: Throwable? = null) : IOException(message, cause)

/**
 * Length-prefixed binary framing codec (`u32` big-endian length header + Wire Protobuf payload)
 * matching `specs/001-androidcode-mvp/contracts/ipc-protocol.md` and `rust/crates/ac-protocol`.
 */
object IpcFrameCodec {
    const val PROTOCOL_VERSION: Int = 1
    const val HEADER_BYTES: Int = 4
    const val MAX_FRAME_BYTES: Int = 16 * 1024 * 1024 // 16 MiB

    fun encodeFrame(payload: ByteArray): ByteArray {
        val len = payload.size
        if (len <= 0) {
            throw IpcFramingException("Frame payload must not be empty")
        }
        if (len > MAX_FRAME_BYTES) {
            throw IpcFramingException("Frame length $len exceeds MAX_FRAME_BYTES ($MAX_FRAME_BYTES)")
        }
        val frame = ByteArray(HEADER_BYTES + len)
        frame[0] = ((len ushr 24) and 0xFF).toByte()
        frame[1] = ((len ushr 16) and 0xFF).toByte()
        frame[2] = ((len ushr 8) and 0xFF).toByte()
        frame[3] = (len and 0xFF).toByte()
        System.arraycopy(payload, 0, frame, HEADER_BYTES, len)
        return frame
    }

    fun writeFrame(output: OutputStream, payload: ByteArray) {
        val frame = encodeFrame(payload)
        output.write(frame)
        output.flush()
    }

    fun readFrame(input: InputStream): ByteArray {
        val header = readExact(input, HEADER_BYTES)
        val lengthUnsigned: Long =
            ((header[0].toLong() and 0xFFL) shl 24) or
                ((header[1].toLong() and 0xFFL) shl 16) or
                ((header[2].toLong() and 0xFFL) shl 8) or
                (header[3].toLong() and 0xFFL)

        if (lengthUnsigned <= 0L) {
            throw IpcFramingException("Invalid zero-length IPC frame")
        }
        if (lengthUnsigned > MAX_FRAME_BYTES.toLong()) {
            throw IpcFramingException(
                "Incoming frame length $lengthUnsigned exceeds MAX_FRAME_BYTES ($MAX_FRAME_BYTES)",
            )
        }
        return readExact(input, lengthUnsigned.toInt())
    }

    fun encodeClientEnvelope(envelope: ClientEnvelope): ByteArray =
        encodeFrame(ClientEnvelope.ADAPTER.encode(envelope))

    fun decodeClientEnvelope(input: InputStream): ClientEnvelope =
        ClientEnvelope.ADAPTER.decode(readFrame(input))

    fun writeClientEnvelope(output: OutputStream, envelope: ClientEnvelope) {
        writeFrame(output, ClientEnvelope.ADAPTER.encode(envelope))
    }

    fun encodeServerEnvelope(envelope: ServerEnvelope): ByteArray =
        encodeFrame(ServerEnvelope.ADAPTER.encode(envelope))

    fun readServerEnvelope(input: InputStream): ServerEnvelope =
        ServerEnvelope.ADAPTER.decode(readFrame(input))

    fun writeServerEnvelope(output: OutputStream, envelope: ServerEnvelope) {
        writeFrame(output, ServerEnvelope.ADAPTER.encode(envelope))
    }

    private fun readExact(input: InputStream, count: Int): ByteArray {
        val buffer = ByteArray(count)
        var offset = 0
        while (offset < count) {
            val read = input.read(buffer, offset, count - offset)
            if (read < 0) {
                throw EOFException("Unexpected EOF while reading IPC frame ($offset/$count bytes)")
            }
            offset += read
        }
        return buffer
    }
}
