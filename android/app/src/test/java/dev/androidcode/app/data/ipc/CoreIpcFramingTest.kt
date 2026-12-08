package dev.androidcode.app.data.ipc

import dev.androidcode.app.proto.AssistantDelta
import dev.androidcode.app.proto.ClientEnvelope
import dev.androidcode.app.proto.HelloAck
import dev.androidcode.app.proto.HelloRequest
import dev.androidcode.app.proto.PromptSubmitRequest
import dev.androidcode.app.proto.ServerEnvelope
import dev.androidcode.app.proto.SessionEvent
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertThrows
import org.junit.Test
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.io.EOFException

class CoreIpcFramingTest {

    @Test
    fun `round trips ClientEnvelope and ServerEnvelope with u32 big endian prefix`() {
        val req = ClientEnvelope(
            request_id = 42L,
            hello = HelloRequest(
                protocol_version = IpcFrameCodec.PROTOCOL_VERSION,
                client_build = "0.1.0-mvp",
            ),
        )
        val promptReq = ClientEnvelope(
            request_id = 43L,
            prompt_submit = PromptSubmitRequest(
                session_id = "sess-1",
                text = "Create a Vite app",
                agent_mode = "build",
            ),
        )

        val out = ByteArrayOutputStream()
        IpcFrameCodec.writeClientEnvelope(out, req)
        IpcFrameCodec.writeClientEnvelope(out, promptReq)

        val bytes = out.toByteArray()
        val firstPayloadLen = ClientEnvelope.ADAPTER.encode(req).size
        val headerLen =
            ((bytes[0].toInt() and 0xFF) shl 24) or
                ((bytes[1].toInt() and 0xFF) shl 16) or
                ((bytes[2].toInt() and 0xFF) shl 8) or
                (bytes[3].toInt() and 0xFF)
        assertEquals(firstPayloadLen, headerLen)

        val input = ByteArrayInputStream(bytes)
        val decoded1 = IpcFrameCodec.decodeClientEnvelope(input)
        val decoded2 = IpcFrameCodec.decodeClientEnvelope(input)

        assertEquals(42L, decoded1.request_id)
        assertEquals(IpcFrameCodec.PROTOCOL_VERSION, decoded1.hello?.protocol_version)
        assertEquals("0.1.0-mvp", decoded1.hello?.client_build)

        assertEquals(43L, decoded2.request_id)
        assertEquals("sess-1", decoded2.prompt_submit?.session_id)
        assertEquals("Create a Vite app", decoded2.prompt_submit?.text)
    }

    @Test
    fun `round trips ServerEnvelope events cleanly`() {
        val ack = ServerEnvelope(
            request_id = 1L,
            hello_ack = HelloAck(
                protocol_version = 1,
                core_pid = 9999,
                core_version = "0.1.0",
            ),
        )
        val delta = ServerEnvelope(
            request_id = 0L,
            session_event = SessionEvent(
                seq_id = 7L,
                session_id = "sess-1",
                turn_id = "turn-1",
                timestamp_ms = 123456789L,
                assistant_delta = AssistantDelta(
                    text_chunk = "Hello!",
                    reasoning_chunk = "Plan step",
                    is_final = false,
                ),
            ),
        )

        val out = ByteArrayOutputStream()
        IpcFrameCodec.writeServerEnvelope(out, ack)
        IpcFrameCodec.writeServerEnvelope(out, delta)

        val input = ByteArrayInputStream(out.toByteArray())
        val decodedAck = IpcFrameCodec.readServerEnvelope(input)
        val decodedDelta = IpcFrameCodec.readServerEnvelope(input)

        assertEquals(9999, decodedAck.hello_ack?.core_pid)
        assertNotNull(decodedDelta.session_event?.assistant_delta)
        assertEquals("Hello!", decodedDelta.session_event?.assistant_delta?.text_chunk)
        assertEquals(7L, decodedDelta.session_event?.seq_id)
    }

    @Test
    fun `rejects zero length oversized and truncated frames`() {
        // Zero length header
        val zeroHeader = byteArrayOf(0, 0, 0, 0)
        assertThrows(IpcFramingException::class.java) {
            IpcFrameCodec.readFrame(ByteArrayInputStream(zeroHeader))
        }

        // Oversized header (MAX_FRAME_BYTES + 1)
        val tooBig = IpcFrameCodec.MAX_FRAME_BYTES + 1
        val hugeHeader = byteArrayOf(
            ((tooBig ushr 24) and 0xFF).toByte(),
            ((tooBig ushr 16) and 0xFF).toByte(),
            ((tooBig ushr 8) and 0xFF).toByte(),
            (tooBig and 0xFF).toByte(),
        )
        assertThrows(IpcFramingException::class.java) {
            IpcFrameCodec.readFrame(ByteArrayInputStream(hugeHeader))
        }

        // Truncated payload
        val truncated = byteArrayOf(0, 0, 0, 10, 1, 2, 3)
        assertThrows(EOFException::class.java) {
            IpcFrameCodec.readFrame(ByteArrayInputStream(truncated))
        }
    }
}
