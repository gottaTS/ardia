package com.ardia.android.sync

import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipboardManager
import android.net.Uri
import android.text.format.DateUtils
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedContent
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.ardia.android.theme.MaterialType
import com.ardia.android.ui.SettingsBadgeTints
import com.ardia.android.ui.SettingsButtonRow
import com.ardia.android.ui.SettingsGroup
import com.ardia.android.ui.SettingsHero
import com.ardia.android.ui.SettingsHeroTile
import com.ardia.android.ui.SettingsIconBadge
import com.ardia.android.ui.SettingsNavRow
import com.ardia.android.ui.Symbol
import com.ardia.design.ArdiaSymbols
import com.ardia.design.Corners
import com.ardia.design.Spacing
import com.ardia.mobile.DeviceKind
import com.ardia.mobile.ViewDevice
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

fun syncStatusWords(state: SyncState, now: Long = System.currentTimeMillis()): String = when (val health = state.health) {
    SyncHealth.Off -> "オフ"
    SyncHealth.Connecting -> "接続中…"
    is SyncHealth.Ok -> when {
        state.cycling -> "同期中…"
        health.syncedAtMs == null -> "オン"
        now - health.syncedAtMs < DateUtils.MINUTE_IN_MILLIS -> "たった今同期しました"
        else -> "最終同期: ${DateUtils.getRelativeTimeSpanString(health.syncedAtMs, now, DateUtils.MINUTE_IN_MILLIS)}"
    }
    SyncHealth.Offline -> if (state.usesDrive) "現在 Google ドライブに接続できません" else "現在同期フォルダにアクセスできません"
    SyncHealth.FolderProblem -> if (state.usesDrive) "Google ドライブに再接続してください" else "同期フォルダをもう一度選択してください"
    SyncHealth.NeedsReset -> "もう一度セットアップが必要です"
    SyncHealth.ChainMissing -> "Mac がこのフォルダへの同期を停止しました"
}

fun syncProblemTitle(state: SyncState): String = if (state.usesDrive) "Google ドライブに再接続" else "同期フォルダを再選択"

private val SyncState.usesDrive: Boolean get() = pairing?.usesDrive == true

private enum class SyncSetupStage { Overview, Connect, Phrase }

@Composable
fun SyncSettingsPage(sync: AndroidSync) {
    val state by sync.state.collectAsState()
    val scope = rememberCoroutineScope()
    val picker = rememberLauncherForActivityResult(ActivityResultContracts.OpenDocumentTree()) { uri: Uri? ->
        if (uri != null) scope.launch { sync.useFolder(uri) }
    }
    val activity = LocalActivity.current
    val signIn = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { result ->
        val host = activity
        if (result.resultCode == Activity.RESULT_OK && host != null) {
            scope.launch { sync.finishGoogleDrive(host, result.data) }
        } else {
            sync.googleDriveCancelled()
        }
    }
    val useDrive: (() -> Unit)? = if (sync.offersGoogleDrive && activity != null) {
        {
            scope.launch {
                val pending = sync.beginGoogleDrive(activity) ?: return@launch
                try {
                    signIn.launch(IntentSenderRequest.Builder(pending).build())
                } catch (error: ActivityNotFoundException) {
                    sync.googleDriveCancelled()
                }
            }
        }
    } else {
        null
    }
    LaunchedEffect(Unit) { sync.start() }
    val legacySyncProblem = state.legacySyncProblem
    if (state.pairing == null && legacySyncProblem != null) {
        SettingsHero(
            title = "Mac と同期",
            subtitle = legacySyncProblem,
            leading = { SettingsHeroTile(ArdiaSymbols.macbookAndIphone, SettingsBadgeTints.blue) },
        )
    } else if (state.pairing == null) {
        var stage by remember { mutableStateOf(if (state.phraseAdded) SyncSetupStage.Connect else SyncSetupStage.Overview) }
        BackHandler(enabled = stage != SyncSetupStage.Overview && !state.connecting) {
            stage = if (stage == SyncSetupStage.Phrase) SyncSetupStage.Connect else SyncSetupStage.Overview
        }
        AnimatedContent(targetState = stage, label = "sync-setup-stage") { shown ->
            Column(Modifier.fillMaxWidth()) {
                when (shown) {
                    SyncSetupStage.Overview -> SyncOverview(
                        offersDrive = useDrive != null,
                        onConnect = { stage = SyncSetupStage.Connect },
                    )
                    SyncSetupStage.Connect -> SyncConnectSteps(
                        sync = sync,
                        state = state,
                        chooseFolder = { picker.launch(null) },
                        useDrive = useDrive,
                        onEnterPhrase = { stage = SyncSetupStage.Phrase },
                    )
                    SyncSetupStage.Phrase -> SyncPhraseEntry(
                        sync = sync,
                        onDone = { stage = SyncSetupStage.Connect },
                    )
                }
            }
        }
    } else {
        PairedPage(sync, state, choose = { picker.launch(null) }, useDrive = useDrive)
    }
}

@Composable
private fun SyncOverview(offersDrive: Boolean, onConnect: () -> Unit) {
    SettingsHero(
        title = "Mac と同期",
        subtitle = "タブ、スペース、ブックマーク、履歴を Mac とこの端末の間で同期します。",
        leading = { SettingsHeroTile(ArdiaSymbols.macbookAndIphone, SettingsBadgeTints.blue) },
        action = {
            Button(
                onClick = onConnect,
                modifier = Modifier.fillMaxWidth().padding(horizontal = 4.dp).height(40.dp),
                shape = Corners.pill,
                contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 16.dp, vertical = 0.dp),
            ) {
                Text("Mac に接続", style = MaterialType.labelLarge, maxLines = 1)
            }
        },
    )
    SettingsGroup(
        header = "同期できる内容",
        footer = if (offersDrive) {
            "Google ドライブまたは指定した同期フォルダにエンドツーエンド暗号化で保存されます。"
        } else {
            "指定した同期フォルダにエンドツーエンド暗号化で保存されます。"
        },
    ) {
        item { BenefitRow(ArdiaSymbols.macbook, "Mac のタブ") }
        item { BenefitRow(ArdiaSymbols.pinFill, "ピン留めタブとスペース") }
        item { BenefitRow(ArdiaSymbols.paperplaneFill, "タブの双方向送信") }
        item { BenefitRow(ArdiaSymbols.clockArrowCirclepath, "履歴とブックマーク") }
    }
}

@Composable
private fun BenefitRow(vector: ImageVector, title: String) {
    SettingsNavRow(
        title = title,
        leading = { SettingsIconBadge(vector, SettingsBadgeTints.blue) },
    )
}

private enum class StepProgress { Upcoming, Current, Done }

@Composable
private fun SyncConnectSteps(
    sync: AndroidSync,
    state: SyncState,
    chooseFolder: () -> Unit,
    useDrive: (() -> Unit)?,
    onEnterPhrase: () -> Unit,
) {
    val context = LocalContext.current
    var scanning by remember { mutableStateOf(false) }
    val canScan = remember(context) { offersSyncCodeScan(context) }
    val scheme = MaterialTheme.colorScheme
    SettingsHero(
        title = "Mac に接続",
        subtitle = null,
        leading = { SettingsHeroTile(ArdiaSymbols.macbookAndIphone, SettingsBadgeTints.blue) },
    )
    SettingsGroup(footer = "復元フレーズはこの端末の安全なストレージに保存されます。") {
        custom {
            Column(Modifier.fillMaxWidth().padding(Spacing.page), verticalArrangement = Arrangement.spacedBy(16.dp)) {
                SetupStep(
                    number = 1,
                    title = "Mac でコードを表示",
                    detail = "設定 › 一般 › 同期 › 別のデバイスを接続",
                    progress = if (state.phraseAdded) StepProgress.Done else StepProgress.Current,
                ) {
                    if (state.phraseAdded) {
                        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            Symbol(ArdiaSymbols.checkmarkCircleFill, size = 18.dp, tint = SettingsBadgeTints.green.container)
                            Text(
                                "復元フレーズを追加済み",
                                modifier = Modifier.weight(1f),
                                style = MaterialType.bodyMedium.copy(fontWeight = FontWeight.Medium),
                                color = SettingsBadgeTints.green.container,
                            )
                            TextButton(onClick = {
                                sync.forgetPhrase()
                                onEnterPhrase()
                            }) { Text("変更") }
                        }
                    } else {
                        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            if (canScan) {
                                Button(
                                    onClick = { scanning = true },
                                    modifier = Modifier.fillMaxWidth().height(38.dp),
                                    shape = Corners.pill,
                                    contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                                ) {
                                    Symbol(ArdiaSymbols.qrcodeViewfinder, size = 16.dp, tint = scheme.onPrimary)
                                    Spacer(Modifier.width(6.dp))
                                    Text("コードをスキャン", style = MaterialType.labelMedium, maxLines = 1)
                                }
                            }
                            FilledTonalButton(
                                onClick = onEnterPhrase,
                                modifier = Modifier.fillMaxWidth().height(38.dp),
                                shape = Corners.pill,
                                contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 12.dp, vertical = 0.dp),
                            ) {
                                Symbol(ArdiaSymbols.characterCursorIbeam, size = 16.dp, tint = scheme.onSecondaryContainer)
                                Spacer(Modifier.width(6.dp))
                                Text("復元フレーズを入力", style = MaterialType.labelMedium, maxLines = 1)
                            }
                        }
                    }
                }
                HorizontalDivider(color = scheme.outlineVariant.copy(alpha = 0.45f))
                SetupStep(
                    number = 2,
                    title = if (useDrive != null) "Mac の同期先を選択" else "Ardia の同期フォルダを選択",
                    detail = if (useDrive != null) {
                        "Google ドライブ、または Mac が同期しているフォルダを選択してください。"
                    } else {
                        "Mac が同期しているフォルダ（Dropbox やこの端末内のフォルダなど）を選択してください。"
                    },
                    progress = if (state.phraseAdded) StepProgress.Current else StepProgress.Upcoming,
                ) {
                    if (state.phraseAdded) {
                        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                            if (useDrive != null) {
                                Button(
                                    onClick = useDrive,
                                    enabled = !state.connecting,
                                    modifier = Modifier.fillMaxWidth(),
                                    shape = Corners.pill,
                                ) {
                                    if (state.connecting) {
                                        CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = scheme.onPrimary)
                                    } else {
                                        Symbol(ArdiaSymbols.checkmarkIcloudFill, size = 18.dp, tint = scheme.onPrimary)
                                    }
                                    Spacer(Modifier.width(8.dp))
                                    Text(if (state.connecting) "接続中…" else SyncLocation.Drive.NAME)
                                }
                            }
                            if (useDrive != null) {
                                FilledTonalButton(
                                    onClick = chooseFolder,
                                    enabled = !state.connecting,
                                    modifier = Modifier.fillMaxWidth(),
                                    shape = Corners.pill,
                                ) {
                                    Symbol(ArdiaSymbols.folderFill, size = 18.dp, tint = scheme.onSecondaryContainer)
                                    Spacer(Modifier.width(8.dp))
                                    Text("フォルダを選択…")
                                }
                            } else {
                                Button(
                                    onClick = chooseFolder,
                                    enabled = !state.connecting,
                                    modifier = Modifier.fillMaxWidth(),
                                    shape = Corners.pill,
                                ) {
                                    if (state.connecting) {
                                        CircularProgressIndicator(Modifier.size(18.dp), strokeWidth = 2.dp, color = scheme.onPrimary)
                                    } else {
                                        Symbol(ArdiaSymbols.folderFill, size = 18.dp, tint = scheme.onPrimary)
                                    }
                                    Spacer(Modifier.width(8.dp))
                                    Text(if (state.connecting) "接続中…" else "フォルダを選択…")
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    Problem(state.problem)
    if (scanning) SyncCodeScanner(sync, onDone = { scanning = false })
}

@Composable
private fun SetupStep(
    number: Int,
    title: String,
    detail: String,
    progress: StepProgress,
    content: @Composable () -> Unit,
) {
    val scheme = MaterialTheme.colorScheme
    val alpha = if (progress == StepProgress.Upcoming) 0.45f else 1f
    Row(
        Modifier.fillMaxWidth().alpha(alpha),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.Top,
    ) {
        Box(
            Modifier
                .padding(top = 2.dp)
                .size(26.dp)
                .clip(CircleShape)
                .then(
                    when (progress) {
                        StepProgress.Done -> Modifier.background(SettingsBadgeTints.green.container)
                        StepProgress.Current -> Modifier.background(scheme.primary)
                        StepProgress.Upcoming -> Modifier.border(1.5.dp, scheme.outline, CircleShape)
                    },
                ),
            contentAlignment = Alignment.Center,
        ) {
            if (progress == StepProgress.Done) {
                Symbol(ArdiaSymbols.checkmark, size = 14.dp, tint = SettingsBadgeTints.green.content)
            } else {
                Text(
                    number.toString(),
                    style = MaterialType.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                    color = if (progress == StepProgress.Current) scheme.onPrimary else scheme.onSurfaceVariant,
                )
            }
        }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(title, style = MaterialType.titleSmall, color = scheme.onSurface)
            Text(detail, style = MaterialType.bodySmall, color = scheme.onSurfaceVariant)
            Spacer(Modifier.height(2.dp))
            content()
        }
    }
}

@Composable
private fun SyncPhraseEntry(sync: AndroidSync, onDone: () -> Unit) {
    val context = LocalContext.current
    val scheme = MaterialTheme.colorScheme
    var phrase by remember { mutableStateOf("") }
    val check = remember(phrase) { if (phrase.isBlank()) null else sync.checkPhrase(phrase) }
    val count = check?.wordCount?.toInt() ?: 0
    val expected = check?.expectedWords?.toInt() ?: 24
    val hasError = check != null && (check.unknownWordIndexes.isNotEmpty() || count > expected)
    SettingsGroup(
        footer = check?.let {
            phraseWords(count, expected, it.unknownWordIndexes.map { idx -> idx.toInt() })
        } ?: "Mac に表示された 24 単語をスペース区切りで入力してください。",
    ) {
        custom {
            Column(Modifier.fillMaxWidth().padding(Spacing.page), verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
                    Text("復元フレーズ", modifier = Modifier.weight(1f), style = MaterialType.titleSmall, color = scheme.onSurface)
                    Text(
                        "$count / $expected",
                        style = MaterialType.labelMedium.copy(fontFamily = FontFamily.Monospace),
                        color = if (count > expected) scheme.error else scheme.onSurfaceVariant,
                    )
                }
                OutlinedTextField(
                    value = phrase,
                    onValueChange = { phrase = it.take(1024) },
                    modifier = Modifier.fillMaxWidth(),
                    minLines = 4,
                    textStyle = MaterialType.bodyLarge.copy(fontFamily = FontFamily.Monospace),
                    placeholder = { Text("24 単語の復元フレーズを入力") },
                    isError = hasError,
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.None,
                        autoCorrectEnabled = false,
                        keyboardType = KeyboardType.Password,
                        imeAction = ImeAction.Done,
                    ),
                )
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (phrase.isEmpty()) {
                        FilledTonalButton(
                            onClick = {
                                val clipboard = context.getSystemService(ClipboardManager::class.java)
                                val pasted = clipboard?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString()
                                if (!pasted.isNullOrBlank()) phrase = pasted.take(1024)
                            },
                            shape = Corners.pill,
                        ) {
                            Symbol(ArdiaSymbols.docOnDoc, size = 16.dp, tint = scheme.onSecondaryContainer)
                            Spacer(Modifier.width(6.dp))
                            Text("貼り付け")
                        }
                    }
                    Spacer(Modifier.weight(1f))
                    Button(
                        enabled = check?.isValid == true,
                        onClick = {
                            if (sync.usePhrase(phrase)) {
                                phrase = ""
                                onDone()
                            }
                        },
                        shape = Corners.pill,
                    ) {
                        Text("このフレーズを使う")
                    }
                }
            }
        }
    }
}

@Composable
private fun PairedPage(sync: AndroidSync, state: SyncState, choose: () -> Unit, useDrive: (() -> Unit)?) {
    val scope = rememberCoroutineScope()
    val now by rememberMinuteClock()
    var confirmStop by remember { mutableStateOf(false) }
    var naming by remember { mutableStateOf(false) }
    val pairing = state.pairing ?: return
    val scheme = MaterialTheme.colorScheme
    val busy = state.cycling || state.connecting
    SettingsHero(
        title = "Mac と同期",
        subtitle = syncStatusWords(state, now),
        leading = { SettingsHeroTile(ArdiaSymbols.macbookAndIphone, SettingsBadgeTints.blue) },
        action = if (state.health is SyncHealth.Ok || state.health == SyncHealth.Offline || busy) {
            {
                FilledTonalButton(
                    enabled = !busy,
                    onClick = { scope.launch { sync.cycleNow() } },
                    shape = Corners.pill,
                ) {
                    if (busy) {
                        CircularProgressIndicator(Modifier.size(16.dp), strokeWidth = 2.dp, color = scheme.onSecondaryContainer)
                    } else {
                        Symbol(ArdiaSymbols.arrowTriangle2Circlepath, size = 18.dp, tint = scheme.onSecondaryContainer)
                    }
                    Spacer(Modifier.width(8.dp))
                    Text(if (busy) "同期中…" else "今すぐ同期")
                }
            }
        } else {
            null
        },
    )
    if (state.pending > 0u) {
        SettingsGroup {
            item {
                SettingsNavRow(
                    title = "送信待ち",
                    value = "${state.pending} 件の変更",
                    leading = { SettingsIconBadge(ArdiaSymbols.clockArrowCirclepath, SettingsBadgeTints.blue) },
                )
            }
        }
    }
    healthAdvice(state.health, pairing.usesDrive)?.let { Explain(it) }
    val devices = state.view?.devices.orEmpty().filter { !it.isCurrent }
    if (devices.isNotEmpty()) {
        SettingsGroup(header = "デバイス") {
            devices.forEach { device ->
                item { DeviceRow(device, now) }
            }
        }
    }
    SettingsGroup(
        header = "この端末",
        footer = "Mac 側に表示されます。お使いのデバイスだけが読めるよう暗号化されています。",
    ) {
        item {
            SettingsNavRow(
                title = pairing.deviceName.ifEmpty { sync.deviceName },
                detail = "Mac に表示される名前",
                leading = { SettingsIconBadge(ArdiaSymbols.iphone, SettingsBadgeTints.blue) },
                onClick = { naming = true },
            )
        }
        if (pairing.usesDrive) {
            val reconnect = state.health == SyncHealth.FolderProblem
            item {
                SettingsNavRow(
                    title = SyncLocation.Drive.NAME,
                    detail = if (reconnect) "Google アカウントに再接続" else "Mac と同じ Google アカウントでログイン中",
                    leading = { SettingsIconBadge(ArdiaSymbols.checkmarkIcloudFill, SettingsBadgeTints.blue) },
                    enabled = !state.connecting && useDrive != null,
                    onClick = useDrive,
                )
            }
            item {
                SettingsNavRow(
                    title = "代わりにフォルダを使用",
                    leading = { SettingsIconBadge(ArdiaSymbols.folderFill, SettingsBadgeTints.blue) },
                    enabled = !state.connecting,
                    onClick = choose,
                )
            }
        } else {
            item {
                SettingsNavRow(
                    title = "フォルダ",
                    value = pairing.folderName.ifEmpty { "同期フォルダ" },
                    leading = { SettingsIconBadge(ArdiaSymbols.folderFill, SettingsBadgeTints.blue) },
                    enabled = !state.connecting,
                    onClick = choose,
                )
            }
            if (useDrive != null) {
                item {
                    SettingsNavRow(
                        title = "代わりに Google ドライブを使用",
                        leading = { SettingsIconBadge(ArdiaSymbols.checkmarkIcloudFill, SettingsBadgeTints.blue) },
                        enabled = !state.connecting,
                        onClick = useDrive,
                    )
                }
            }
        }
    }
    Problem(state.problem)
    SettingsGroup(footer = "この端末の同期を停止します。開いているタブはこのまま残ります。") {
        item {
            SettingsButtonRow(
                title = if (state.stopping) "停止中…" else "同期を停止…",
                destructive = true,
                enabled = !state.stopping,
                busy = state.stopping,
                leading = { SettingsIconBadge(ArdiaSymbols.stopCircleFill, SettingsBadgeTints.pink) },
                onClick = { confirmStop = true },
            )
        }
    }
    if (confirmStop) {
        AlertDialog(
            onDismissRequest = { confirmStop = false },
            title = { Text("同期を停止しますか？") },
            text = { Text(if (pairing.usesDrive) "この端末の同期を解除し、復元フレーズの削除と Google ドライブからのサインアウトを行います。再度同期するには復元フレーズが必要です。現在のタブはそのまま残ります。" else "この端末の同期を解除し、復元フレーズを削除します。再度同期するには復元フレーズが必要です。現在のタブはそのまま残ります。") },
            confirmButton = {
                TextButton(onClick = {
                    confirmStop = false
                    scope.launch { sync.stop() }
                }) { Text("同期を停止", color = scheme.error) }
            },
            dismissButton = { TextButton(onClick = { confirmStop = false }) { Text("キャンセル") } },
        )
    }
    if (naming) {
        var name by remember { mutableStateOf(pairing.deviceName) }
        AlertDialog(
            onDismissRequest = { naming = false },
            title = { Text("端末名") },
            text = {
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(SyncPairing.LONGEST_NAME) },
                    singleLine = true,
                    keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.Words, imeAction = ImeAction.Done),
                )
            },
            confirmButton = {
                TextButton(enabled = SyncPairing.cleanDeviceName(name).isNotEmpty(), onClick = {
                    naming = false
                    sync.setDeviceName(name)
                }) { Text("保存") }
            },
            dismissButton = { TextButton(onClick = { naming = false }) { Text("キャンセル") } },
        )
    }
}

@Composable
private fun DeviceRow(device: ViewDevice, now: Long) {
    val vector = if (device.kind == DeviceKind.MAC) ArdiaSymbols.macbook else ArdiaSymbols.iphone
    val seen = device.lastSeen?.let { "最終確認: ${DateUtils.getRelativeTimeSpanString(it, now, DateUtils.MINUTE_IN_MILLIS)}" }
    SettingsNavRow(
        title = device.name.ifEmpty { if (device.kind == DeviceKind.MAC) "Mac" else "スマートフォン" },
        value = seen,
        leading = { SettingsIconBadge(vector, SettingsBadgeTints.blue) },
    )
}

private fun healthAdvice(health: SyncHealth, drive: Boolean): String? = when (health) {
    SyncHealth.FolderProblem -> if (drive) "Google ドライブを開けませんでした。下の Google ドライブをタップして Mac と同じ Google アカウントを選択してください。" else "同期フォルダを開けませんでした。下からもう一度選択してください。"
    SyncHealth.NeedsReset -> "この端末の同期データを読み込めません。一度同期を停止し、復元フレーズで再接続してください。"
    SyncHealth.ChainMissing -> if (drive) "Google ドライブから Mac の同期データが見つかりません。Mac 側で同期をオンに戻すか、現在の同期先を選択してください。" else "このフォルダから Mac の同期データが見つかりません。Mac 側で同期をオンに戻すか、現在の同期フォルダを選択してください。"
    SyncHealth.Offline -> "まもなく自動で再試行します。"
    else -> null
}

private fun phraseWords(count: Int, expected: Int, unknown: List<Int>): String = when {
    unknown.isNotEmpty() -> "${unknown.first() + 1} 語目を確認してください"
    count < expected -> "$expected 語中 $count 語入力済み"
    count > expected -> "$count 語入力されています（規定は $expected 語）"
    else -> "$expected 語"
}

@Composable
private fun rememberMinuteClock() = remember { mutableLongStateOf(System.currentTimeMillis()) }.also { clock ->
    LaunchedEffect(Unit) {
        while (true) {
            delay(30_000)
            clock.longValue = System.currentTimeMillis()
        }
    }
}

@Composable
private fun Explain(text: String) {
    Text(text, modifier = Modifier.padding(horizontal = 32.dp, vertical = 8.dp), style = MaterialType.bodyMedium, color = MaterialTheme.colorScheme.onSurfaceVariant)
}

@Composable
private fun Problem(text: String?) {
    if (text == null) return
    Text(text, modifier = Modifier.padding(horizontal = 32.dp, vertical = 8.dp), style = MaterialType.bodyMedium, color = MaterialTheme.colorScheme.error)
}
