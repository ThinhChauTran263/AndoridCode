package dev.androidcode.app.ui

import android.Manifest
import android.os.Build
import android.os.SystemClock
import android.util.Log
import androidx.test.core.app.ActivityScenario
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import androidx.test.rule.GrantPermissionRule
import dev.androidcode.app.MainActivity
import dev.androidcode.app.core.CoreForegroundService
import dev.androidcode.app.core.KeystoreSecretStore
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.rules.RuleChain
import org.junit.rules.TestRule
import org.junit.runner.RunWith
import java.io.File
import java.security.SecureRandom

/**
 * P2-05 (C7): Settings -> Hosts in the real ZCode WebView against the real `:core` daemon and a real sshd.
 *
 * Host side (see .agent/evidence/P2-05/ui-hosts-watcher.ps1): container `ac-ui-sshd` published on 127.0.0.1:22241,
 * reached from the emulator as 10.0.2.2:22241. The watcher reacts to the `UI_HOSTS` log lines this test writes
 * (authorize the app's PUBLIC key, rotate the server host keys) and to `UI_SHOT` (screencap of emulator-5554).
 * Nothing secret is logged: only the public half of the generated key, never the keystore master secret.
 */
@RunWith(AndroidJUnit4::class)
class HostsSettingsUiTest {
    private val ctx get() = InstrumentationRegistry.getInstrumentation().targetContext

    @get:Rule
    val chain: TestRule = run {
        val base = RuleChain.outerRule(WebShellPrefsRule())
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            base.around(GrantPermissionRule.grant(Manifest.permission.POST_NOTIFICATIONS))
        } else {
            base
        }
    }

    private fun hostsFiles(): List<File> = listOf(
        File(ctx.filesDir, "config/hosts.toml"),
        File(ctx.filesDir, "config/known_hosts"),
    )

    private fun wipeHostsState() {
        hostsFiles().forEach { it.delete() }
        File(ctx.filesDir, "secrets/ssh").deleteRecursively()
    }

    @Before
    fun cleanBefore() = wipeHostsState()

    @After
    fun cleanAfter() {
        runCatching { KeystoreSecretStore(ctx).deleteSecret(MASTER_REF) }
        runCatching { CoreForegroundService.notifySecretDeleted(ctx, MASTER_REF) }
        wipeHostsState()
    }

    @Test
    fun addProbeTofuTestConnectionAndHostKeyMismatchBlock() {
        ActivityScenario.launch(MainActivity::class.java).use { scenario ->
            val ui = WebShellDriver(scenario)
            ui.awaitWebView(30_000L)
            // The shell exposes this hook only once the :core websocket connection is established.
            ui.waitUntil("shell connected to :core", 60_000L, "typeof window.__AC_RUN_LIVE_PREVIEW__ === 'function'")
            ui.evalRaw(HELPERS_JS)

            // The same event the top bar / sidebar fires to open the extensions drawer.
            ui.evalRaw("window.dispatchEvent(new Event('androidcode:open-extensions')); 1")
            ui.waitUntil("extensions drawer", 20_000L, "document.querySelector('[data-androidcode-extensions-drawer]') !== null")
            ui.waitUntil("Hosts tab button", 10_000L, "window.__acT.tabButton('Hosts') !== null")
            assertEquals("ok", ui.evalString("window.__acT.clickTab('Hosts')"))
            ui.waitUntil("hosts tab body", 10_000L, "window.__acT.tab() !== null")
            ui.waitUntil("empty list", 20_000L, "window.__acT.text().indexOf('No hosts yet') >= 0")
            requestHostScreenshot("p2-05-hosts-empty")

            // 1. Add host.
            fillAndSave(ui)
            ui.waitUntil("host row", 20_000L, "window.__acT.text().indexOf('$USER@$ADDRESS:$PORT') >= 0")
            assertTrue("new host must start untrusted", ui.evalString("window.__acT.text()").contains("Host key not trusted yet"))
            requestHostScreenshot("p2-05-hosts-added")

            // 2. Without the keystore master secret the key actions fail with a clear error (known gap, see REPORT).
            assertEquals("ok", ui.evalString("window.__acT.click('Generate key')"))
            ui.waitUntil("SETUP_REQUIRED notice", 20_000L, "/keystore secret|not available|SETUP_REQUIRED/i.test(window.__acT.text())")
            requestHostScreenshot("p2-05-hosts-setup-required")

            // 3. Provide a throwaway master secret the same way production will: Keystore-encrypted file + push to :core.
            val master = CharArray(64).also { arr ->
                val hex = "0123456789abcdef"
                val rnd = SecureRandom()
                for (i in arr.indices) arr[i] = hex[rnd.nextInt(16)]
            }
            assertTrue("keystore must accept the test master secret", KeystoreSecretStore(ctx).putSecret(MASTER_REF, master))
            CoreForegroundService.notifySecretUpdated(ctx, MASTER_REF)

            // 4. Generate key until the daemon has the secret, then read the PUBLIC key.
            var publicKey = ""
            val keyDeadline = SystemClock.elapsedRealtime() + 40_000L
            while (SystemClock.elapsedRealtime() < keyDeadline && publicKey.isEmpty()) {
                SystemClock.sleep(1_500L)
                ui.evalString("window.__acT.click('Generate key')")
                SystemClock.sleep(1_500L)
                publicKey = ui.evalString("window.__acT.publicKey()").trim()
            }
            assertTrue("expected an OpenSSH public key, got: ${publicKey.take(40)}", publicKey.startsWith("ssh-"))
            assertFalse("UI must never show private key material", ui.evalString("window.__acT.text()").contains("PRIVATE"))
            assertFalse("UI must never show private key material", publicKey.contains("PRIVATE"))
            requestHostScreenshot("p2-05-hosts-public-key")

            // 5. TOFU: first sight shows the fingerprint, nothing is trusted until the user confirms.
            assertEquals("ok", ui.evalString("window.__acT.click('Check host key')"))
            ui.waitUntil("TOFU prompt", 30_000L, "window.__acT.text().indexOf('New host key') >= 0")
            val shownFp = ui.evalString("window.__acT.text()")
            assertTrue("TOFU prompt must show a SHA256 fingerprint: $shownFp", Regex("SHA256:[A-Za-z0-9+/=]{20,}").containsMatchIn(shownFp))
            assertTrue("host must still be untrusted before the user confirms", shownFp.contains("Host key not trusted yet"))
            requestHostScreenshot("p2-05-hosts-tofu-prompt")

            assertEquals("ok", ui.evalString("window.__acT.click('Trust this fingerprint')"))
            ui.waitUntil("host key pinned", 30_000L, "window.__acT.text().indexOf('Host key matches') >= 0 && window.__acT.text().indexOf('Pinned SHA256:') >= 0")
            requestHostScreenshot("p2-05-hosts-pinned")

            // 6. Authorize the app's public key on the container, then probe via Test connection.
            Log.i("UI_HOSTS", "authkey $publicKey")
            SystemClock.sleep(4_000L)
            var connected = false
            val testDeadline = SystemClock.elapsedRealtime() + 60_000L
            while (SystemClock.elapsedRealtime() < testDeadline && !connected) {
                ui.evalString("window.__acT.click('Test connection')")
                SystemClock.sleep(4_000L)
                connected = ui.evalString("window.__acT.text()").contains("Connected in")
            }
            val afterTest = ui.evalString("window.__acT.text()")
            assertTrue("Test connection must report latency and probe result, got: ${afterTest.take(400)}", connected)
            assertTrue("probe must report an os/arch line: ${afterTest.take(400)}", Regex("Connected in \\d+ ms - \\S+ \\S+").containsMatchIn(afterTest))
            requestHostScreenshot("p2-05-hosts-test-connection")

            // 7. Host key change: hard block, no accept path in the UI.
            Log.i("UI_HOSTS", "rotate")
            var blocked = false
            val mismatchDeadline = SystemClock.elapsedRealtime() + 90_000L
            while (SystemClock.elapsedRealtime() < mismatchDeadline && !blocked) {
                SystemClock.sleep(4_000L)
                ui.evalString("window.__acT.click('Check host key')")
                SystemClock.sleep(2_500L)
                blocked = ui.evalBool("window.__acT.alertText().length > 0")
            }
            val alert = ui.evalString("window.__acT.alertText()")
            assertTrue("mismatch must raise a blocking alert, got: '$alert'", blocked)
            assertTrue("alert must say the host key changed / mismatch: $alert", Regex("changed|mismatch", RegexOption.IGNORE_CASE).containsMatchIn(alert))
            assertEquals("Test connection must be disabled while blocked", "disabled", ui.evalString("window.__acT.click('Test connection')"))
            assertEquals("no way to accept a changed key from the UI", "nobtn", ui.evalString("window.__acT.click('Trust this fingerprint')"))
            assertTrue("old pin must be kept, not overwritten", ui.evalString("window.__acT.text()").contains("Pinned SHA256:"))
            requestHostScreenshot("p2-05-hosts-key-mismatch-blocked")

            // 8. Remove host through the UI (cleanup is part of the flow).
            assertEquals("ok", ui.evalString("window.__acT.click('Remove $HOST_ID')"))
            ui.waitUntil("host removed", 20_000L, "window.__acT.text().indexOf('No hosts yet') >= 0")
        }
    }

    private fun fillAndSave(ui: WebShellDriver) {
        mapOf(
            "Id" to HOST_ID,
            "Label" to "UI sshd",
            "Address" to ADDRESS,
            "Port" to PORT,
            "User" to USER,
        ).forEach { (label, value) ->
            assertEquals("field $label", "ok", ui.evalString("window.__acT.setField('$label', '$value')"))
        }
        SystemClock.sleep(300L)
        assertEquals("ok", ui.evalString("window.__acT.click('Save host')"))
    }

    private companion object {
        const val MASTER_REF = "ssh:master"
        const val HOST_ID = "ui-sshd"
        const val ADDRESS = "10.0.2.2"
        const val PORT = "22241"
        const val USER = "acui"

        /** Test-only DOM helpers; React-controlled inputs need the native value setter plus an input event. */
        val HELPERS_JS = """
            (function() {
              window.__acT = {
                norm: function(s) { return (s || '').replace(/\s+/g, ' ').trim(); },
                tab: function() { return document.querySelector('[data-testid="hosts-tab"]'); },
                text: function() { var t = this.tab(); return t ? this.norm(t.innerText) : ''; },
                alertText: function() { var t = this.tab(); var a = t ? t.querySelector('[role="alert"]') : null; return a ? this.norm(a.innerText) : ''; },
                publicKey: function() { var t = this.tab(); var a = t ? t.querySelector('textarea') : null; return a ? a.value : ''; },
                tabButton: function(label) {
                  var ts = document.querySelectorAll('[role="tab"]');
                  for (var i = 0; i < ts.length; i++) { if (this.norm(ts[i].textContent).indexOf(label) === 0) return ts[i]; }
                  return null;
                },
                clickTab: function(label) { var b = this.tabButton(label); if (!b) return 'nobtn'; b.click(); return 'ok'; },
                btn: function(label) {
                  var t = this.tab(); if (!t) return null;
                  var bs = t.querySelectorAll('button');
                  for (var i = 0; i < bs.length; i++) {
                    if (this.norm(bs[i].textContent) === label || bs[i].getAttribute('aria-label') === label) return bs[i];
                  }
                  return null;
                },
                click: function(label) {
                  var b = this.btn(label);
                  if (!b) return 'nobtn';
                  if (b.disabled) return 'disabled';
                  b.click();
                  return 'ok';
                },
                setField: function(label, value) {
                  var t = this.tab(); if (!t) return 'notab';
                  var ls = t.querySelectorAll('label');
                  for (var i = 0; i < ls.length; i++) {
                    if (this.norm(ls[i].textContent) === label) {
                      var inp = ls[i].querySelector('input'); if (!inp) return 'noinput';
                      var setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value').set;
                      setter.call(inp, value);
                      inp.dispatchEvent(new Event('input', { bubbles: true }));
                      return 'ok';
                    }
                  }
                  return 'nofield';
                }
              };
              return 1;
            })()
        """.trimIndent()
    }
}
