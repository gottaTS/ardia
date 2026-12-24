package com.ardia.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import com.ardia.android.ArdiaRustApp
import com.ardia.android.theme.MaterialType
import com.ardia.design.ArdiaSymbols
import com.ardia.logins.NativeLogins
import com.ardia.logins.PasswordsState
import java.util.concurrent.atomic.AtomicLong
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

internal object PasswordsWords {
    const val title = "パスワード"
    const val autofill = "デスクトップのパスワードを自動入力"
    const val fillFooter = "Ardia 内（シークレットタブを含む）でのみ使用されます。生体認証または画面ロックが必要です。"
    const val offerToSave = "パスワードの保存を提案"
    const val offerToSaveFooter = "保存したパスワードはデスクトップに同期されます。シークレットタブでは提案しません。"
    const val clearNeverSaved = "保存しないサイトを消去"
    const val syncOffTitle = "同期がオフです"
    const val syncOffDetail = "同期をオンにすると、デスクトップに保存したパスワードを Ardia のタブで自動入力できます。"
    const val setUpSync = "同期をセットアップ"
    const val syncUnavailableDetail = "パスワードは同期を通じてデスクトップから取得しますが、このビルドでは同期を利用できません。"
    const val unsupportedTitle = "パスワードを利用できません"
    const val unsupportedDetail = "この端末ではデスクトップからのパスワード自動入力に対応していません。"
    const val unreadDetail = "パスワード設定をまだ読み込めていません。続く場合は、パスワード画面を開き直してください。"
    const val leftTitle = "パスワードがこの端末に残っています"
    const val leftFooter = "デスクトップのパスワードをこの端末から削除できませんでした。削除するとデスクトップからの自動入力もオフになります。"
    const val leftAction = "パスワードを削除"
    const val leftOnPhone = "パスワードがこの端末に残っています。下から削除してください。"
    const val saveFailed = "設定を保存できなかったため、自動入力はオフのままです。もう一度お試しください。"
    const val offNotSaved = "設定を保存できませんでした。パスワードはオフのままで、保存を再試行しています。"
    const val needsScreenLock = "パスワードを自動入力するには、この端末で画面ロックを設定してください。"
    const val lockUnavailable = "現在、指紋認証と画面ロックを確認できません。あとでもう一度お試しください。"

    fun neverSaved(count: Int): String = when (count) {
        0 -> ""
        else -> "%,d 件のサイトでは保存を提案しません。".format(java.util.Locale.US, count)
    }
}

internal enum class PasswordsView { Ready, SyncOff, Unread, Unsupported }

internal fun passwordsView(state: PasswordsState?, syncEnabled: Boolean, syncAvailable: Boolean): PasswordsView = when {
    syncEnabled && state?.supported == true -> PasswordsView.Ready
    !syncEnabled && (!syncAvailable || state?.supported != false) -> PasswordsView.SyncOff
    state == null -> PasswordsView.Unread
    else -> PasswordsView.Unsupported
}

internal fun passwordsReadyLine(state: PasswordsState): String = when {
    state.leftOnPhone -> PasswordsWords.leftOnPhone
    state.saveFailed -> PasswordsWords.saveFailed
    state.offNotSaved -> PasswordsWords.offNotSaved
    state.needsScreenLock -> PasswordsWords.needsScreenLock
    state.lockUnavailable -> PasswordsWords.lockUnavailable
    else -> ""
}

@Composable
internal fun PasswordsPane(syncOffered: Boolean, openSync: (() -> Unit)? = null) {
    val context = LocalContext.current
    val app = context.applicationContext
    val sync = (app as? ArdiaRustApp)?.sync?.collectAsState()?.value
    val syncEnabled = sync?.state?.collectAsState()?.value?.isEnabled == true
    val scope = rememberCoroutineScope()
    var state by remember { mutableStateOf<PasswordsState?>(null) }
    var removing by remember { mutableStateOf(false) }
    val latest = remember { AtomicLong() }
    val ask: (suspend () -> PasswordsState) -> Unit = { action ->
        val asked = latest.incrementAndGet()
        scope.launch {
            val read = runCatching { withContext(Dispatchers.IO) { action() } }.getOrNull()
            if (read != null && asked == latest.get()) state = read
        }
    }
    val changes by NativeLogins.changes.collectAsState()
    LaunchedEffect(changes, syncEnabled) { ask { NativeLogins.state(app) } }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { ask { NativeLogins.state(app) } }
    val shown = state
    val view = passwordsView(shown, syncEnabled, syncOffered)
    when {
        view == PasswordsView.Ready && shown != null -> {
            SettingsGroup(footer = PasswordsWords.fillFooter) {
                item {
                    SettingsToggleRow(PasswordsWords.autofill, on = shown.providerEnabled, detail = passwordsReadyLine(shown).ifEmpty { null }) { on ->
                        ask { NativeLogins.setEnabled(app, on) }
                    }
                }
            }
            if (shown.providerEnabled) {
                SettingsGroup(footer = listOf(PasswordsWords.offerToSaveFooter, PasswordsWords.neverSaved(shown.neverSaved)).filter { it.isNotEmpty() }.joinToString(" ")) {
                    item {
                        SettingsToggleRow(PasswordsWords.offerToSave, on = shown.offersToSave) { on ->
                            ask { NativeLogins.setOffersToSave(app, on) }
                        }
                    }
                    if (shown.neverSaved > 0) {
                        item {
                            SettingsButtonRow(PasswordsWords.clearNeverSaved) { ask { NativeLogins.clearNeverSaved(app) } }
                        }
                    }
                }
            }
        }
        view == PasswordsView.SyncOff && syncOffered && openSync != null -> {
            SettingsGroup(header = PasswordsWords.syncOffTitle, footer = PasswordsWords.syncOffDetail) {
                item { SettingsNavRow(PasswordsWords.setUpSync, onClick = openSync) }
            }
        }
        else -> SettingsEmptyState(
            title = if (view == PasswordsView.SyncOff) PasswordsWords.syncOffTitle else PasswordsWords.unsupportedTitle,
            message = when (view) {
                PasswordsView.SyncOff -> if (syncOffered) PasswordsWords.syncOffDetail else PasswordsWords.syncUnavailableDetail
                PasswordsView.Unread -> PasswordsWords.unreadDetail
                else -> PasswordsWords.unsupportedDetail
            },
        )
    }
    if (shown?.leftOnPhone == true) {
        SettingsGroup(header = PasswordsWords.leftTitle, footer = PasswordsWords.leftFooter) {
            item {
                SettingsButtonRow(PasswordsWords.leftAction, destructive = true, enabled = !removing, busy = removing) {
                    removing = true
                    val asked = latest.incrementAndGet()
                    scope.launch {
                        val read = runCatching { withContext(Dispatchers.IO) { NativeLogins.removeFromPhone(app) } }.getOrNull()
                        if (read != null && asked == latest.get()) state = read
                        removing = false
                    }
                }
            }
        }
    }
}

@Composable
private fun SettingsEmptyState(title: String, message: String) {
    val scheme = MaterialTheme.colorScheme
    Column(
        Modifier
            .fillMaxWidth()
            .padding(start = 32.dp, end = 32.dp, top = 96.dp)
            .semantics(mergeDescendants = true) {
                heading()
                contentDescription = "$title. $message"
            },
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Symbol(ArdiaSymbols.lockFill, size = 48.dp, tint = scheme.onSurfaceVariant)
        Text(title, style = MaterialType.titleMedium, color = scheme.onSurface, textAlign = TextAlign.Center)
        Text(message, style = MaterialType.bodyMedium, color = scheme.onSurfaceVariant, textAlign = TextAlign.Center)
    }
}
