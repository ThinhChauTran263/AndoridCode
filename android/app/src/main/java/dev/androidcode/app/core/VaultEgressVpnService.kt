package dev.androidcode.app.core

import android.content.Context
import android.content.Intent
import android.net.ConnectivityManager
import android.net.IpPrefix
import android.net.NetworkCapabilities
import android.net.VpnService
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelFileDescriptor
import android.util.Log
import java.io.FileInputStream
import java.net.Inet4Address
import java.net.Inet6Address
import java.net.InetAddress
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.atomic.AtomicBoolean

/**
 * FX5 (RT-09r): Time-boxed Per-App Egress Filter [VpnService] active ONLY during an
 * active Temp Raw Access window.
 *
 * - Scoped strictly to AndroidCode (`addAllowedApplication(packageName)`) so other apps are untouched.
 * - Excludes loopback (`127.0.0.0/8`) so the local Rust daemon RPC & Phantom proxy stay reachable.
 * - Excludes `/32` routes for user-approved `allowed_hosts` (native API 33+ `excludeRoute(IpPrefix)`,
 *   with exact complementary IPv4 CIDR routing on API 28-32), while routing all other egress
 *   (`0.0.0.0/0`) into this TUN sinkhole where unauthorized packets are logged and dropped!
 * - Auto-stops immediately when `expiresAtMs` elapses or when [ACTION_STOP_RAW_WINDOW] is sent.
 * - Detects active third-party VPN conflicts ([isOtherVpnActive]) so the grant sheet requires
 *   a second explicit confirmation acknowledging unprotected egress.
 */
class VaultEgressVpnService : VpnService() {

    private var tunInterface: ParcelFileDescriptor? = null
    private var drainThread: Thread? = null
    private val mainHandler = Handler(Looper.getMainLooper())
    private var expiryRunnable: Runnable? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val action = intent?.action ?: ACTION_STOP_RAW_WINDOW
        if (action == ACTION_STOP_RAW_WINDOW) {
            teardownTunnel("explicit_stop")
            stopSelf()
            return START_NOT_STICKY
        }

        val allowedHosts = intent?.getStringArrayListExtra(EXTRA_ALLOWED_HOSTS)
            ?: intent?.getStringExtra(EXTRA_ALLOWED_HOSTS)
                ?.split(",")
                ?.map { it.trim() }
                ?.filter { it.isNotEmpty() }
            ?: emptyList()
        val expiresAtMs = intent?.getLongExtra(EXTRA_EXPIRES_AT_MS, 0L) ?: 0L
        val nowMs = System.currentTimeMillis()
        if (expiresAtMs <= nowMs) {
            teardownTunnel("expired_before_start")
            stopSelf()
            return START_NOT_STICKY
        }

        val boundedDurationMs = (expiresAtMs - nowMs).coerceAtMost(60L * 60L * 1000L)
        Thread({
            startSinkholeTunnel(allowedHosts, boundedDurationMs)
        }, "ac-vault-vpn-start").start()
        return START_NOT_STICKY
    }

    private fun startSinkholeTunnel(allowedHosts: List<String>, durationMs: Long) {
        teardownTunnel("reconfigure")
        val resolvedAllowedV4 = resolveAllowedIpv4(allowedHosts)
        val resolvedAllowedV6 = resolveAllowedIpv6(allowedHosts)
        try {
            val builder = Builder()
                .setSession("AndroidCode Vault Raw Egress Filter")
                .addAddress("10.250.250.2", 32)
                .addAddress("fd00:ac::2", 128)
                // FX-G3: Route DNS through sinkhole address inside TUN so arbitrary DNS exfil
                // (`*.exfil.test`) is trapped and dropped while pre-resolved allowed /32s stay excluded!
                .addDnsServer("10.250.250.1")
                .setMtu(1500)

            runCatching { builder.addAllowedApplication(packageName) }

            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                builder.addRoute("0.0.0.0", 0)
                // Note: Android VpnService.check() rejects loopback (127.0.0.0/8, ::1/128) with
                // IllegalArgumentException("Bad address") because Linux table `local` (pref 0)
                // always keeps loopback off TUN automatically.
                for (ip in resolvedAllowedV4) {
                    if (!ip.isLoopbackAddress && !ip.isAnyLocalAddress && !ip.isMulticastAddress) {
                        builder.excludeRoute(IpPrefix(ip, 32))
                    }
                }
                // FX-G3: Sinkhole ALL IPv6 egress (`::/0`) except allowed IPv6 `/128`s!
                runCatching {
                    builder.addRoute("::", 0)
                    for (ip6 in resolvedAllowedV6) {
                        if (!ip6.isLoopbackAddress && !ip6.isAnyLocalAddress && !ip6.isMulticastAddress) {
                            builder.excludeRoute(IpPrefix(ip6, 128))
                        }
                    }
                }.onFailure { err ->
                    Log.w(TAG, "IPv6 sinkhole route warning: ${err.message}")
                }
            } else {
                // API 28-32: install complementary IPv4 CIDR routes excluding loopback and allowed /32s
                val excluded = buildList {
                    add(CidrRange(ipToUInt("127.0.0.0"), 8))
                    for (ip in resolvedAllowedV4) {
                        add(CidrRange(bytesToUInt(ip.address), 32))
                    }
                }
                for (r in complementIpv4Routes(excluded)) {
                    builder.addRoute(uintToIpv4String(r.network), r.prefixLen)
                }
                runCatching { builder.addRoute("::", 0) }
            }

            val pfd = builder.establish()
            if (pfd == null) {
                Log.w(TAG, "VpnService.Builder.establish() returned null (user consent not granted or another VPN active)")
                running.set(false)
                return
            }
            tunInterface = pfd
            running.set(true)
            activeAllowedHosts.clear()
            activeAllowedHosts.addAll(allowedHosts)

            val stopTask = Runnable {
                teardownTunnel("window_expired")
                stopSelf()
            }
            expiryRunnable = stopTask
            mainHandler.postDelayed(stopTask, durationMs)

            drainThread = Thread({
                drainAndDropUnauthorizedPackets(pfd)
            }, "ac-vault-vpn-drain").apply { start() }
            Log.i(
                TAG,
                "VaultEgressVpnService active for ${durationMs}ms; allowedHosts=$allowedHosts " +
                    "(${resolvedAllowedV4.size} IPv4, ${resolvedAllowedV6.size} IPv6, DNS sinkhole=10.250.250.1)",
            )
        } catch (err: Throwable) {
            Log.e(TAG, "Failed to establish VaultEgressVpnService: ${err.message}", err)
            teardownTunnel("establish_error")
        }
    }

    private fun drainAndDropUnauthorizedPackets(pfd: ParcelFileDescriptor) {
        val buf = ByteArray(32767)
        try {
            FileInputStream(pfd.fileDescriptor).use { fis ->
                while (running.get() && !Thread.currentThread().isInterrupted) {
                    val n = fis.read(buf)
                    if (n <= 0) break
                    val version = (buf[0].toInt() ushr 4) and 0x0F
                    if (version == 4 && n >= 20) {
                        val dstIp = "${buf[16].toInt() and 0xFF}.${buf[17].toInt() and 0xFF}.${buf[18].toInt() and 0xFF}.${buf[19].toInt() and 0xFF}"
                        val proto = buf[9].toInt() and 0xFF
                        val ihl = (buf[0].toInt() and 0x0F) * 4
                        val dstPort = if ((proto == 6 || proto == 17) && n >= ihl + 4) {
                            ((buf[ihl + 2].toInt() and 0xFF) shl 8) or (buf[ihl + 3].toInt() and 0xFF)
                        } else {
                            0
                        }
                        val kind = if (dstPort == 53 || dstIp == "10.250.250.1") "vpn_dns_blocked" else "vpn_egress_blocked"
                        blockedFlows.add("$kind:$dstIp:$dstPort")
                        if (blockedFlows.size > 128) {
                            blockedFlows.removeAt(0)
                        }
                    } else if (version == 6 && n >= 40) {
                        val nextHdr = buf[6].toInt() and 0xFF
                        val dstPort = if ((nextHdr == 6 || nextHdr == 17) && n >= 44) {
                            ((buf[42].toInt() and 0xFF) shl 8) or (buf[43].toInt() and 0xFF)
                        } else {
                            0
                        }
                        blockedFlows.add("vpn_ipv6_blocked:v6:$dstPort")
                        if (blockedFlows.size > 128) {
                            blockedFlows.removeAt(0)
                        }
                    }
                    // Packet intentionally dropped (not forwarded) — sinkhole egress filter!
                }
            }
        } catch (_: Throwable) {
            // Expected when TUN fd is closed on teardown
        }
    }

    private fun teardownTunnel(reason: String) {
        expiryRunnable?.let { mainHandler.removeCallbacks(it) }
        expiryRunnable = null
        running.set(false)
        drainThread?.interrupt()
        drainThread = null
        runCatching { tunInterface?.close() }
        tunInterface = null
        activeAllowedHosts.clear()
        Log.i(TAG, "VaultEgressVpnService stopped ($reason)")
    }

    override fun onRevoke() {
        teardownTunnel("revoked_by_os")
        stopSelf()
        super.onRevoke()
    }

    override fun onDestroy() {
        teardownTunnel("destroyed")
        super.onDestroy()
    }

    private data class CidrRange(val network: Long, val prefixLen: Int)

    private fun resolveAllowedIpv4(hosts: List<String>): List<Inet4Address> {
        val out = mutableListOf<Inet4Address>()
        for (raw in hosts) {
            val h = raw.trim().removePrefix("https://").removePrefix("http://").substringBefore("/").substringBefore(":")
            if (h.isEmpty()) continue
            runCatching {
                InetAddress.getAllByName(h).filterIsInstance<Inet4Address>().forEach { out.add(it) }
            }
        }
        return out
    }

    private fun resolveAllowedIpv6(hosts: List<String>): List<Inet6Address> {
        val out = mutableListOf<Inet6Address>()
        for (raw in hosts) {
            val noPath = raw.trim().removePrefix("https://").removePrefix("http://").substringBefore("/")
            val h = if (noPath.startsWith("[")) {
                noPath.substringAfter("[").substringBefore("]")
            } else {
                noPath.substringBefore(":")
            }.trim()
            if (h.isEmpty()) continue
            runCatching {
                InetAddress.getAllByName(h).filterIsInstance<Inet6Address>().forEach { out.add(it) }
            }
        }
        return out
    }

    private fun bytesToUInt(b: ByteArray): Long =
        (((b[0].toLong() and 0xFF) shl 24) or
            ((b[1].toLong() and 0xFF) shl 16) or
            ((b[2].toLong() and 0xFF) shl 8) or
            (b[3].toLong() and 0xFF))

    private fun ipToUInt(ip: String): Long = bytesToUInt(InetAddress.getByName(ip).address)

    private fun uintToIpv4String(v: Long): String =
        "${(v ushr 24) and 0xFF}.${(v ushr 16) and 0xFF}.${(v ushr 8) and 0xFF}.${v and 0xFF}"

    private fun complementIpv4Routes(exclusions: List<CidrRange>): List<CidrRange> {
        var current = listOf(CidrRange(0L, 0))
        for (ex in exclusions) {
            val next = mutableListOf<CidrRange>()
            for (r in current) {
                next.addAll(subtractCidr(r, ex))
            }
            current = next
        }
        return current
    }

    private fun subtractCidr(base: CidrRange, excl: CidrRange): List<CidrRange> {
        val baseSize = 1L shl (32 - base.prefixLen)
        val baseEnd = base.network + baseSize - 1L
        val exclSize = 1L shl (32 - excl.prefixLen)
        val exclEnd = excl.network + exclSize - 1L
        if (exclEnd < base.network || excl.network > baseEnd) return listOf(base)
        if (excl.network <= base.network && exclEnd >= baseEnd) return emptyList()
        if (base.prefixLen >= 32) return emptyList()
        val half = 1L shl (31 - base.prefixLen)
        val left = CidrRange(base.network, base.prefixLen + 1)
        val right = CidrRange(base.network + half, base.prefixLen + 1)
        return subtractCidr(left, excl) + subtractCidr(right, excl)
    }

    companion object {
        private const val TAG = "VaultEgressVpn"
        const val ACTION_START_RAW_WINDOW = "dev.androidcode.app.vault.START_RAW_EGRESS_VPN"
        const val ACTION_STOP_RAW_WINDOW = "dev.androidcode.app.vault.STOP_RAW_EGRESS_VPN"
        const val EXTRA_ALLOWED_HOSTS = "allowed_hosts"
        const val EXTRA_EXPIRES_AT_MS = "expires_at_ms"

        private val running = AtomicBoolean(false)
        private val activeAllowedHosts = CopyOnWriteArrayList<String>()
        private val blockedFlows = CopyOnWriteArrayList<String>()

        fun isRunning(): Boolean = running.get()

        fun recentBlockedFlows(): List<String> = blockedFlows.toList()

        /**
         * Returns true when ANOTHER VPN (not [VaultEgressVpnService]) is currently active on the device.
         * Per FX5, the Temp Raw Access UI MUST show an explicit warning and require a 2nd confirmation.
         */
        fun isOtherVpnActive(context: Context): Boolean {
            if (running.get()) return false
            val cm = context.getSystemService(Context.CONNECTIVITY_SERVICE) as? ConnectivityManager
                ?: return false
            val active = cm.activeNetwork ?: return false
            val caps = cm.getNetworkCapabilities(active) ?: return false
            return caps.hasTransport(NetworkCapabilities.TRANSPORT_VPN)
        }

        fun startForRawWindow(context: Context, allowedHosts: List<String>, expiresAtMs: Long): Boolean {
            if (isOtherVpnActive(context)) {
                Log.w(TAG, "Cannot start VaultEgressVpnService: another VPN is already active")
                return false
            }
            if (VpnService.prepare(context) != null) {
                Log.w(TAG, "Cannot start VaultEgressVpnService: user VPN consent required")
                return false
            }
            val intent = Intent(context, VaultEgressVpnService::class.java).apply {
                action = ACTION_START_RAW_WINDOW
                putStringArrayListExtra(EXTRA_ALLOWED_HOSTS, ArrayList(allowedHosts))
                putExtra(EXTRA_EXPIRES_AT_MS, expiresAtMs)
            }
            context.startService(intent)
            return true
        }

        fun stopRawWindow(context: Context) {
            val intent = Intent(context, VaultEgressVpnService::class.java).apply {
                action = ACTION_STOP_RAW_WINDOW
            }
            runCatching { context.startService(intent) }
        }
    }
}
