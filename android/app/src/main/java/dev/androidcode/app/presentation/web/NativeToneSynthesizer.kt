package dev.androidcode.app.presentation.web

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.util.Log
import org.json.JSONArray
import java.util.concurrent.Executors
import kotlin.math.PI
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin

/**
 * Native Android PCM16 harmonic chime synthesizer for Voice Chat Open/Close cues and
 * Bot completion alerts.
 *
 * Uses `AudioTrack.MODE_STREAM` (aligned to >= 2x minBufferSize with 120ms trailing silence)
 * so short synthesized cues play cleanly on every Android 11-15 OEM audio HAL without being
 * dropped or clipped, and restores any active SpeechRecognizer beep-mute before playing.
 */
object NativeToneSynthesizer {
    private const val TAG = "NativeToneSynth"
    private const val SAMPLE_RATE = 44_100
    private const val ATTACK_SEC = 0.006
    private const val RELEASE_SEC = 0.008
    private const val FLOOR_RATIO = 0.012
    private const val VOLUME_EXPONENT = 1.25
    private const val MAX_TOTAL_SEC = 2.5
    private const val TRAILING_SILENCE_SEC = 0.12

    @Volatile
    var onBeforePlayTone: (() -> Unit)? = null

    private val executor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "ac-tone-synth").apply { isDaemon = true }
    }

    private data class ToneStep(
        val freq: Double,
        val start: Double,
        val dur: Double,
        val gain: Double,
    )

    fun playStepsJson(stepsJson: String?, outputGain: Float, volume: Float): Boolean {
        val raw = stepsJson?.trim().orEmpty()
        if (raw.isEmpty() || volume <= 0f) return false
        val steps = runCatching { parseSteps(raw) }.getOrNull() ?: return false
        if (steps.isEmpty()) return false

        val clampedVol = volume.toDouble().coerceIn(0.0, 1.0)
        val clampedOut = outputGain.toDouble().coerceIn(0.05, 1.0)
        val perceptualVol = clampedVol.pow(VOLUME_EXPONENT)

        // Ensure our own SpeechRecognizer beep mute doesn't silence an intentional Voice/Alert cue
        runCatching { onBeforePlayTone?.invoke() }

        executor.execute {
            runCatching {
                val pcm = renderPcm16(steps, clampedOut, perceptualVol)
                if (pcm.isEmpty()) return@execute
                playStreamTrack(pcm)
            }.onFailure { err ->
                Log.w(TAG, "Failed to play native tone cue: ${err.message}", err)
            }
        }
        return true
    }

    private fun parseSteps(raw: String): List<ToneStep> {
        val arr = JSONArray(raw)
        val out = ArrayList<ToneStep>(arr.length())
        for (i in 0 until min(arr.length(), 16)) {
            val obj = arr.optJSONObject(i) ?: continue
            val freq = obj.optDouble("freq", 0.0)
            val start = obj.optDouble("start", 0.0)
            val dur = obj.optDouble("dur", 0.0)
            val gain = obj.optDouble("gain", 1.0)
            if (freq in 40.0..12_000.0 && dur in 0.01..2.0 && start >= 0.0) {
                out.add(
                    ToneStep(
                        freq = freq,
                        start = start.coerceAtMost(2.0),
                        dur = dur,
                        gain = gain.coerceIn(0.0, 1.2),
                    ),
                )
            }
        }
        return out
    }

    private fun smoothstep(t: Double): Double {
        val x = t.coerceIn(0.0, 1.0)
        return x * x * (3.0 - 2.0 * x)
    }

    private fun renderPcm16(
        steps: List<ToneStep>,
        outputGain: Double,
        perceptualVol: Double,
    ): ShortArray {
        val activeSec = min(MAX_TOTAL_SEC, steps.maxOf { it.start + it.dur } + 0.03)
        val totalSec = activeSec + TRAILING_SILENCE_SEC
        val totalSamples = max(1, ceil(totalSec * SAMPLE_RATE).toInt())
        val mix = DoubleArray(totalSamples)
        val lnFloor = ln(FLOOR_RATIO)

        for (step in steps) {
            val safeDur = max(ATTACK_SEC + RELEASE_SEC + 0.01, step.dur)
            val startIdx = max(0, (step.start * SAMPLE_RATE).toInt())
            val endIdx = min(totalSamples, ((step.start + safeDur) * SAMPLE_RATE).toInt())
            val peak = min(0.95, perceptualVol * step.gain * outputGain * 1.15)
            val decaySpan = max(0.001, safeDur - ATTACK_SEC - RELEASE_SEC)
            val omega = 2.0 * PI * step.freq / SAMPLE_RATE

            for (i in startIdx until endIdx) {
                val n = i - startIdx
                val t = n.toDouble() / SAMPLE_RATE
                val env = when {
                    t < ATTACK_SEC -> peak * smoothstep(t / ATTACK_SEC)
                    t < safeDur - RELEASE_SEC -> {
                        val u = (t - ATTACK_SEC) / decaySpan
                        peak * exp(lnFloor * u)
                    }
                    else -> {
                        val u = (t - (safeDur - RELEASE_SEC)) / RELEASE_SEC
                        (peak * FLOOR_RATIO) * (1.0 - smoothstep(u))
                    }
                }
                // Warm fundamental + gentle 2nd harmonic so tiny phone speakers reproduce chords crisply
                val wave = sin(omega * n) * 0.84 + sin(2.0 * omega * n) * 0.16
                mix[i] += wave * env
            }
        }

        val pcm = ShortArray(totalSamples)
        for (i in 0 until totalSamples) {
            val clipped = mix[i].coerceIn(-0.96, 0.96)
            pcm[i] = (clipped * Short.MAX_VALUE).toInt().toShort()
        }
        return pcm
    }

    private fun playStreamTrack(pcm: ShortArray) {
        val minBuf = AudioTrack.getMinBufferSize(
            SAMPLE_RATE,
            AudioFormat.CHANNEL_OUT_MONO,
            AudioFormat.ENCODING_PCM_16BIT,
        )
        val bufferBytes = max(if (minBuf > 0) minBuf * 2 else 8192, 8192)
        val attrs = AudioAttributes.Builder()
            .setUsage(AudioAttributes.USAGE_MEDIA)
            .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
            .build()
        val format = AudioFormat.Builder()
            .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(SAMPLE_RATE)
            .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
            .build()
        val track = AudioTrack.Builder()
            .setAudioAttributes(attrs)
            .setAudioFormat(format)
            .setBufferSizeInBytes(bufferBytes)
            .setTransferMode(AudioTrack.MODE_STREAM)
            .build()
        if (track.state != AudioTrack.STATE_INITIALIZED) {
            Log.w(TAG, "AudioTrack failed to initialize (state=${track.state})")
            runCatching { track.release() }
            return
        }
        try {
            track.setVolume(AudioTrack.getMaxVolume())
            track.play()
            var offset = 0
            while (offset < pcm.size) {
                val chunk = min(2048, pcm.size - offset)
                val written = track.write(pcm, offset, chunk, AudioTrack.WRITE_BLOCKING)
                if (written <= 0) break
                offset += written
            }
            Log.i(TAG, "Played native voice/alert cue (${pcm.size} samples, ${pcm.size * 1000 / SAMPLE_RATE}ms)")
            Thread.sleep(120L)
        } finally {
            runCatching { track.stop() }
            runCatching { track.release() }
        }
    }
}
