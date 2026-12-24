package com.ardia.android.ui

import android.app.role.RoleManager
import android.content.Context
import android.content.Intent
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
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
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import com.ardia.android.BuildConfig
import com.ardia.android.update.AppUpdates
import com.ardia.android.browse.Browser
import com.ardia.android.filtering.AndroidBlocking
import com.ardia.android.filtering.BlockingOverview
import com.ardia.android.reading.ModelReadiness
import com.ardia.android.reading.SummaryWriterChoice
import com.ardia.android.media.isSplit
import com.ardia.android.sync.AndroidSync
import com.ardia.android.system.AppLinks
import com.ardia.android.telemetry.Counted
import com.ardia.android.telemetry.NativeTelemetry
import com.ardia.android.telemetry.usageSharingRows
import com.ardia.android.theme.MaterialType
import com.ardia.android.theme.appearanceOf
import com.ardia.android.theme.materialYouOn
import com.ardia.blocking.BlockingCategory
import com.ardia.design.ArdiaLogoMark
import com.ardia.design.ArdiaSymbols
import com.ardia.mobile.SettingKey
import com.ardia.mobile.SettingValue
import com.ardia.mobile.TabOrigin
import kotlinx.coroutines.launch
import java.text.NumberFormat
import java.util.Calendar

private val archiveChoices = listOf(
    "oneHour" to "1時間後",
    "fourHours" to "4時間後",
    "twelveHours" to "12時間後",
    "day" to "1日後",
    "threeDays" to "3日後",
    "week" to "7日後",
    "never" to "しない",
)

private val appLinkChoices = listOf(
    AppLinks.IN_ARDIA to "Ardia",
    AppLinks.IN_APP to "アプリ",
)

private val swipeChoices = listOf(
    "screenEdges" to "画面端",
    "anywhere" to "どこでも",
    "disabled" to "オフ",
)

private val skipChoices = listOf("10", "15", "30").map { it to "${it}秒" }

private object PictureInPictureWords {
    const val keepsPlaying = "バックグラウンドで再生を続ける"
    const val keepsPlayingFooter = "タブを切り替えたり Ardia を離れても動画や音楽の再生を続けます。"
    const val miniPlayer = "ミニプレーヤー"
    const val miniPlayerFooter = "別のタブで再生中のメディアを表示します。タップすると戻ります。"
    const val everySpace = "すべてのスペースで表示"
    const val everySpaceFooter = "再生中のスペース以外でも表示します。"
    const val automatic = "自動ピクチャー・イン・ピクチャー"
    const val automaticFooter = "全画面再生中の動画は Ardia を離れると小窓で表示されます。"
    const val skipLength = "スキップ秒数"
    const val skipLengthFooter = "スキップボタンで移動する時間です。"
}

private object PinchWords {
    const val title = "ピンチで要約"
    const val subtitle = "ページ上でピンチインするか、ページメニューから「ページを要約」を選ぶと、読んでいるページの上に短い要約を表示します。"
    const val onDevice = "この端末内"
    const val onDeviceDetail = "Gemini Nano（対応端末のみ）"
    const val chatGPT = "ChatGPT"
    const val chatGPTDetail = "ChatGPT Plus / Pro プラン"
    const val onDeviceFooter = "既定では、ページのテキストはこの端末の外へ送信されません。"
    const val chatGPTFooter = "ChatGPT を選ぶと、通常ページから抽出したテキストを当方のサーバーを経由せず、この端末から直接 OpenAI に送信します。シークレットタブのページは、要約カードで「ChatGPT で要約」をタップしない限り端末内にとどまります。利用量は ChatGPT の上限に含まれます。"
    const val offFooter = "オンにするまで無効です。ピンチインまたは「ページを要約」を選んだときのみページを読み取ります。"
}

@Composable
private fun settingText(browser: Browser, key: SettingKey, fallback: String): String {
    val values by browser.store.settingValues.collectAsState()
    return (values[key] as? SettingValue.Text)?.v1 ?: fallback
}

@Composable
private fun settingFlag(browser: Browser, key: SettingKey, fallback: Boolean): Boolean {
    val values by browser.store.settingValues.collectAsState()
    return (values[key] as? SettingValue.Bool)?.v1 ?: fallback
}

internal fun offeredBrowserRole(context: Context): RoleManager? = context.getSystemService(RoleManager::class.java)?.takeIf {
    it.isRoleAvailable(RoleManager.ROLE_BROWSER) && !it.isRoleHeld(RoleManager.ROLE_BROWSER)
}

@Composable
internal fun GeneralPane(browser: Browser, open: (SettingsPane) -> Unit) {
    val context = LocalContext.current
    var offeredRole by remember(context) { mutableStateOf(offeredBrowserRole(context)) }
    val askDefault = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) {
        offeredRole = offeredBrowserRole(context)
    }
    val clearsOnExit = settingFlag(browser, SettingKey.CLEAR_DATA_ON_EXIT, false)
    val settings by browser.store.settingValues.collectAsState()
    val explicitSettings by browser.store.explicitSettings.collectAsState()
    val appLinks = AppLinks.choice(settings, explicitSettings)
    offeredRole?.let { roles ->
        SettingsGroup {
            item {
                SettingsNavRow(
                    "既定のブラウザ",
                    leading = { SettingsIconBadge(ArdiaSymbols.safariFill, SettingsBadgeTints.blue) },
                ) {
                    askDefault.launch(roles.createRequestRoleIntent(RoleManager.ROLE_BROWSER))
                }
            }
        }
    }
    SettingsGroup(header = "リンク") {
        item {
            SettingsPickerRow(
                "アプリリンクを開く場所",
                appLinkChoices,
                appLinks,
                leading = { SettingsIconBadge(ArdiaSymbols.arrowUpForwardAppFill, SettingsBadgeTints.blue) },
            ) { browser.store.setText(SettingKey.APP_LINKS, it) }
        }
    }
    SettingsGroup(header = "プライバシー") {
        item {
            SettingsNavRow(
                "閲覧データを削除",
                leading = { SettingsIconBadge(ArdiaSymbols.trash, SettingsBadgeTints.pink) },
            ) { open(SettingsPane.ClearData) }
        }
        item {
            SettingsToggleRow(
                "終了時にデータを削除",
                clearsOnExit,
                leading = { SettingsIconBadge(ArdiaSymbols.handRaisedFill, SettingsBadgeTints.pink) },
            ) { browser.setClearsDataOnExit(it) }
        }
        usageSharingRows(browser) { open(SettingsPane.WhatsSent) }
    }
    SettingsGroup(header = "情報") {
        item {
            SettingsNavRow(
                "Ardia をもう一度セットアップ",
                leading = { SettingsIconBadge(ArdiaSymbols.handWaveFill, SettingsBadgeTints.blue) },
            ) {
                browser.store.set(SettingKey.ONBOARDING_STEP, SettingValue.Unset)
                browser.store.setFlag(SettingKey.FINISHED_ONBOARDING, false)
                browser.closeSettings()
            }
        }
        item {
            SettingsNavRow(
                "Ardia について",
                leading = { SettingsIconBadge(ArdiaSymbols.info, SettingsBadgeTints.blue) },
                dot = rememberUpdateDot(),
            ) { open(SettingsPane.About) }
        }
    }
}

@Composable
internal fun TabsPane(browser: Browser) {
    val context = LocalContext.current
    val interval = settingText(browser, SettingKey.AUTO_ARCHIVE_INTERVAL, "never")
    val values by browser.store.settingValues.collectAsState()
    val grid = (values[SettingKey.DECK_GRID] as? SettingValue.Bool)?.v1 == true
    val showGrid: (Boolean) -> Unit = { next ->
        if (next != grid) {
            browser.store.setFlag(SettingKey.DECK_GRID, next)
            if (next) NativeTelemetry.countPublic(Counted.DeckGridShown, browser.incognito.value)
        }
    }
    SettingsGroup(header = "タブ表示", footer = "開いているタブの並び順です。下部のバーを上へスワイプすると表示できます。") {
        item { SettingsCheckRow("スタック", !grid) { showGrid(false) } }
        item { SettingsCheckRow("グリッド", grid) { showGrid(true) } }
    }
    SettingsGroup(header = "自動整理", footer = "指定した期間使っていないタブをアーカイブへ移動します。") {
        item {
            SettingsPickerRow(
                "使っていないタブをアーカイブ",
                archiveChoices,
                interval,
                leading = { SettingsIconBadge(ArdiaSymbols.archiveboxFill, SettingsBadgeTints.amber) },
            ) {
                browser.store.setText(SettingKey.AUTO_ARCHIVE_INTERVAL, it)
                browser.runAutoArchive()
            }
        }
    }
    SettingsGroup(header = "エクスポート") {
        item {
            SettingsNavRow(
                "開いているタブを書き出す",
                leading = { SettingsIconBadge(ArdiaSymbols.squareAndArrowUpFill, SettingsBadgeTints.blue) },
            ) { exportOpenTabs(context, browser) }
        }
    }
}

private fun exportOpenTabs(context: Context, browser: Browser) {
    val urls = browser.visibleTabs(privately = false).map { it.url }.filter { it.startsWith("https://") || it.startsWith("http://") }
    if (urls.isEmpty()) {
        browser.notice("開いているタブはありません")
        return
    }
    val send = Intent(Intent.ACTION_SEND)
        .setType("text/plain")
        .putExtra(Intent.EXTRA_SUBJECT, "Ardia で開いているタブ")
        .putExtra(Intent.EXTRA_TEXT, urls.joinToString("\n"))
    runCatching { context.startActivity(Intent.createChooser(send, "Ardia で開いているタブ")) }
}

@Composable
internal fun PictureInPicturePane(browser: Browser) {
    val keepsPlaying = settingFlag(browser, SettingKey.KEEPS_PLAYING, true)
    val miniPlayer = settingFlag(browser, SettingKey.MINI_PLAYER, true)
    val everySpace = settingFlag(browser, SettingKey.MINI_PLAYER_EVERY_SPACE, false)
    val automatic = settingFlag(browser, SettingKey.AUTO_PICTURE_IN_PICTURE, true)
    val skip = settingText(browser, SettingKey.MEDIA_SKIP_SECONDS, "15")
    val split = browser.snapshot.collectAsState().value.spaces.isSplit()
    SettingsGroup(footer = PictureInPictureWords.keepsPlayingFooter) {
        item {
            SettingsToggleRow(
                PictureInPictureWords.keepsPlaying,
                keepsPlaying,
                leading = { SettingsIconBadge(ArdiaSymbols.speakerWave2Fill, SettingsBadgeTints.pink) },
            ) { browser.store.setFlag(SettingKey.KEEPS_PLAYING, it) }
        }
    }
    SettingsGroup(footer = PictureInPictureWords.miniPlayerFooter) {
        item {
            SettingsToggleRow(
                PictureInPictureWords.miniPlayer,
                miniPlayer,
                leading = { SettingsIconBadge(ArdiaSymbols.playFill, SettingsBadgeTints.pink) },
            ) { browser.store.setFlag(SettingKey.MINI_PLAYER, it) }
        }
    }
    if (split && miniPlayer) {
        SettingsGroup(footer = PictureInPictureWords.everySpaceFooter) {
            item {
                SettingsToggleRow(
                    PictureInPictureWords.everySpace,
                    everySpace,
                    leading = { SettingsIconBadge(ArdiaSymbols.squareStack, SettingsBadgeTints.pink) },
                ) { browser.store.setFlag(SettingKey.MINI_PLAYER_EVERY_SPACE, it) }
            }
        }
    }
    SettingsGroup(footer = PictureInPictureWords.automaticFooter) {
        item {
            SettingsToggleRow(
                PictureInPictureWords.automatic,
                automatic,
                leading = { SettingsIconBadge(ArdiaSymbols.pipEnter, SettingsBadgeTints.pink) },
            ) { browser.store.setFlag(SettingKey.AUTO_PICTURE_IN_PICTURE, it) }
        }
    }
    SettingsGroup(footer = PictureInPictureWords.skipLengthFooter) {
        item {
            SettingsPickerRow(
                PictureInPictureWords.skipLength,
                skipChoices,
                skip,
                leading = { SettingsIconBadge(ArdiaSymbols.forwardFill, SettingsBadgeTints.pink) },
            ) { browser.store.setText(SettingKey.MEDIA_SKIP_SECONDS, it) }
        }
    }
}

@Composable
internal fun SearchPane(browser: Browser, open: (SettingsPane) -> Unit) {
    val engineId = settingText(browser, SettingKey.SEARCH_ENGINE, "google")
    val suggestions = settingFlag(browser, SettingKey.SEARCH_SUGGESTIONS, true)
    val engineName = remember(engineId) { browser.store.omnibox.currentEngine().name }
    val siteCount = remember { runCatching { browser.store.omnibox.siteSearches().size }.getOrDefault(0) }
    SettingsGroup(header = "検索エンジン") {
        item {
            SettingsNavRow(
                "検索エンジン",
                value = engineName,
                leading = { SettingsIconBadge(ArdiaSymbols.magnifyingglass, SettingsBadgeTints.sky) },
            ) { open(SettingsPane.SearchEngine) }
        }
        item {
            SettingsNavRow(
                SiteSearchWords.title,
                value = SiteSearchWords.count(siteCount),
                leading = { SettingsIconBadge(ArdiaSymbols.globe, SettingsBadgeTints.sky) },
            ) { open(SettingsPane.CustomSiteSearches) }
        }
        item {
            SettingsToggleRow(
                "検索候補",
                suggestions,
                leading = { SettingsIconBadge(ArdiaSymbols.sparkles, SettingsBadgeTints.sky) },
            ) {
                browser.store.setFlag(SettingKey.SEARCH_SUGGESTIONS, it)
            }
        }
    }
}

@Composable
internal fun SearchEnginePane(browser: Browser) {
    val current = settingText(browser, SettingKey.SEARCH_ENGINE, "google")
    val engines = remember { browser.store.omnibox.engines().filter { !it.custom } }
    SettingsGroup {
        engines.forEach { engine ->
            item {
                SettingsCheckRow(engine.name, engine.id == current) {
                    browser.store.setText(SettingKey.SEARCH_ENGINE, engine.id)
                    browser.store.configureSearch()
                }
            }
        }
    }
}

private object BlockingWords {
    const val header = "コンテンツブロック"
    const val ads = "広告をブロック"
    const val trackers = "トラッカーをブロック"
    const val cookieBanners = "Cookie バナーをブロック"
    const val turnOn = "コンテンツブロックを有効にする"
    const val offFooter = "コンテンツブロックはオフのため、すべてのサイトで広告・トラッカー・Cookie バナーが読み込まれます。"
    const val update = "フィルターリストを更新"
    const val trustedHeader = "信頼済みサイト"
    const val trustedFooter = "これらのサイトでは広告・トラッカー・Cookie バナーが読み込まれます。"
    const val unblock = "再びブロック"
    const val offline = "オフラインです。オンラインに戻るとフィルターリストが更新されます。"
}

private fun listsFooter(overview: BlockingOverview, now: Long): String {
    val numbers = NumberFormat.getIntegerInstance()
    val lists = "フィルターリスト ${numbers.format(overview.listCount)} 件"
    val rules = "ルール ${numbers.format(overview.ruleCount)} 件"
    val updated = when {
        overview.isUpdating -> "更新中…"
        overview.lastUpdated != null -> "更新: ${DateUtils.getRelativeTimeSpanString(overview.lastUpdated, now, DateUtils.MINUTE_IN_MILLIS)}"
        else -> null
    }
    val trouble = overview.problem ?: if (overview.isOffline) BlockingWords.offline else null
    return listOfNotNull("$lists / $rules", updated, trouble).joinToString(" ")
}

@Composable
private fun ContentBlockingGroups(blocking: AndroidBlocking, openFilterLists: () -> Unit) {
    val overview by blocking.overview.collectAsState()
    val scope = rememberCoroutineScope()
    val now = remember(overview.lastUpdated, overview.isUpdating) { System.currentTimeMillis() }
    SettingsGroup(header = BlockingWords.header, footer = if (overview.isEnabled) listsFooter(overview, now) else BlockingWords.offFooter) {
        if (!overview.isEnabled) {
            item { SettingsButtonRow(BlockingWords.turnOn) { blocking.turnOn() } }
        } else {
            item {
                SettingsToggleRow(
                    BlockingWords.ads,
                    overview.blocksAds,
                    leading = { SettingsIconBadge(ArdiaSymbols.handRaisedFill, SettingsBadgeTints.teal) },
                ) { blocking.setCategory(BlockingCategory.ADS, it) }
            }
            item {
                SettingsToggleRow(
                    BlockingWords.trackers,
                    overview.blocksTrackers,
                    leading = { SettingsIconBadge(ArdiaSymbols.checkmarkShieldFill, SettingsBadgeTints.teal) },
                ) { blocking.setCategory(BlockingCategory.TRACKERS, it) }
            }
            item {
                SettingsToggleRow(
                    BlockingWords.cookieBanners,
                    overview.hidesCookieBanners,
                    leading = { SettingsIconBadge(ArdiaSymbols.eraserFill, SettingsBadgeTints.teal) },
                ) { blocking.setCategory(BlockingCategory.COOKIE_BANNERS, it) }
            }
            item { FilterListsRow(blocking, open = openFilterLists) }
            item { SettingsButtonRow(BlockingWords.update, busy = overview.isUpdating) { scope.launch { blocking.updateNow() } } }
        }
    }
    if (overview.isEnabled && overview.trustedSites.isNotEmpty()) {
        SettingsGroup(header = BlockingWords.trustedHeader, footer = BlockingWords.trustedFooter) {
            overview.trustedSites.forEach { host ->
                item {
                    SettingsNavRow(host, value = BlockingWords.unblock, valueActs = true) {
                        blocking.blockOnSiteAgain(host)
                    }
                }
            }
        }
    }
}

@Composable
internal fun SiteSettingsPane(browser: Browser, open: (SettingsPane) -> Unit) {
    val swipe = settingText(browser, SettingKey.SWIPE_NAVIGATION, "screenEdges")
    val collapses = settingFlag(browser, SettingKey.COLLAPSE_BOTTOM_BAR, true)
    ContentBlockingGroups(browser.blocking) { open(SettingsPane.FilterLists) }
    SettingsGroup(header = "ブラウジング") {
        item {
            SettingsPickerRow(
                "スワイプで戻る・進む",
                swipeChoices,
                swipe,
                leading = { SettingsIconBadge(ArdiaSymbols.handDrawFill, SettingsBadgeTints.blue) },
            ) { browser.store.setText(SettingKey.SWIPE_NAVIGATION, it) }
        }
        item {
            SettingsToggleRow(
                "下部バーを折りたたむ",
                collapses,
                leading = { SettingsIconBadge(ArdiaSymbols.platterFilledBottomAndArrowDownIphone, SettingsBadgeTints.teal) },
            ) { browser.store.setFlag(SettingKey.COLLAPSE_BOTTOM_BAR, it) }
        }
    }
    SitePermissionsGroup(browser.sitePermissions)
}

@Composable
internal fun ExperimentalPane(browser: Browser, open: (SettingsPane) -> Unit) {
    SettingsGroup {
        item {
            SettingsNavRow(
                "Browse for Me",
                value = com.ardia.android.reading.browseForMeRowValue(browser.reading),
                leading = { SettingsIconBadge(ArdiaSymbols.sparkles, SettingsBadgeTints.purple) },
            ) { open(SettingsPane.BrowseForMe) }
        }
        item {
            SettingsNavRow(
                PinchWords.title,
                value = pinchRowValue(browser),
                leading = { SettingsIconBadge(ArdiaSymbols.docPlaintext, SettingsBadgeTints.purple) },
            ) { open(SettingsPane.PinchToSummarize) }
        }
    }
}

@Composable
private fun pinchRowValue(browser: Browser): String {
    val reading = browser.reading
    val on by reading.choices.summariesOn.collectAsState()
    val writer by reading.choices.writer.collectAsState()
    val cloud by reading.cloud.collectAsState()
    val connected = cloud?.isConnected?.collectAsState()?.value == true
    return when {
        !on -> "Off"
        writer == SummaryWriterChoice.ChatGPT && cloud != null -> if (connected) PinchWords.chatGPT else "ChatGPT, Not Connected"
        else -> PinchWords.onDevice
    }
}

@Composable
internal fun PinchToSummarizePane(browser: Browser) {
    val reading = browser.reading
    val on by reading.choices.summariesOn.collectAsState()
    val writer by reading.choices.writer.collectAsState()
    val cloud by reading.cloud.collectAsState()
    val connected = cloud?.isConnected?.collectAsState()?.value == true
    var readiness by remember { mutableStateOf<ModelReadiness?>(null) }
    LaunchedEffect(reading) { readiness = reading.modelReadiness() }
    val choosesChatGPT = cloud != null && writer == SummaryWriterChoice.ChatGPT
    SettingsHero(PinchWords.title, PinchWords.subtitle) { SettingsAvatarTile(ArdiaSymbols.sparkles, SettingsLayout.heroTile) }
    SettingsGroup(footer = if (on) null else PinchWords.offFooter) {
        item { SettingsToggleRow(PinchWords.title, on) { reading.turnSummaries(it) } }
    }
    if (on) {
        val footer = when {
            cloud == null -> listOfNotNull(PinchWords.onDeviceFooter, readinessNote(reading.model.name, readiness)).joinToString(" ")
            choosesChatGPT -> PinchWords.chatGPTFooter
            else -> "${PinchWords.onDeviceFooter} ${PinchWords.chatGPTFooter}"
        }
        SettingsGroup(footer = footer) {
            item {
                SettingsCheckRow(PinchWords.onDevice, !choosesChatGPT, detail = PinchWords.onDeviceDetail) {
                    reading.chooseWriter(SummaryWriterChoice.OnDevice)
                }
            }
            if (cloud != null) {
                item {
                    SettingsCheckRow(PinchWords.chatGPT, choosesChatGPT, detail = PinchWords.chatGPTDetail, enabled = connected) {
                        reading.chooseWriter(SummaryWriterChoice.ChatGPT)
                    }
                }
            }
        }
    }
}

private fun readinessNote(name: String, readiness: ModelReadiness?): String? = when (readiness) {
    is ModelReadiness.Missing -> if (readiness.isDownloading) "$name is downloading. Until then, you’ll see the page’s key lines." else "${readiness.reason}. You’ll see the page’s key lines instead."
    else -> null
}

@Composable
internal fun AppearancePane(browser: Browser, sync: AndroidSync?, open: (SettingsPane) -> Unit) {
    val values by browser.store.settingValues.collectAsState()
    val choice = remember(values) { appearanceOf(values) }
    val interfaceStyle = (values[SettingKey.INTERFACE_STYLE] as? SettingValue.Text)?.v1 ?: "glass"
    val clarity = (values[SettingKey.GLASS_CLARITY] as? SettingValue.Number)?.v1 ?: 0.5
    val glass = glassClarityOffer(choice.material, interfaceStyle, reduceTransparency = false)
    val syncEnabled = syncStateOf(sync)?.isEnabled == true
    AppearancePreviewCard(choice, interfaceStyle, clarity)
    ColorGroup(browser, choice, syncEnabled, open)
    SchemeGroup(browser, choice, offersSync = syncEnabled)
    InterfaceStyleGroup(browser, choice, interfaceStyle)
    if (glass != GlassClarityOffer.Hidden) GlassGroup(browser, clarity, reduced = glass == GlassClarityOffer.Reduced)
    if (!choice.material) BarGroups(browser, choice)
    AppIconGroup()
}

@Composable
internal fun ThemeSettingsPane(browser: Browser, sync: AndroidSync?) {
    val values by browser.store.settingValues.collectAsState()
    ThemePane(browser, remember(values) { appearanceOf(values) }, syncEnabled = syncStateOf(sync)?.isEnabled == true)
}

private enum class ClearRange(val title: String, val phrase: String) {
    LastHour("過去1時間", "過去1時間の"),
    Today("今日", "今日の"),
    TodayAndYesterday("今日と昨日", "今日と昨日の"),
    AllTime("全期間", "全期間の"),
}

private fun ClearRange.since(now: Long): Long? {
    val midnight = Calendar.getInstance().apply {
        timeInMillis = now
        set(Calendar.HOUR_OF_DAY, 0)
        set(Calendar.MINUTE, 0)
        set(Calendar.SECOND, 0)
        set(Calendar.MILLISECOND, 0)
    }
    return when (this) {
        ClearRange.LastHour -> now - 3_600_000L
        ClearRange.Today -> midnight.timeInMillis
        ClearRange.TodayAndYesterday -> midnight.apply { add(Calendar.DAY_OF_YEAR, -1) }.timeInMillis
        ClearRange.AllTime -> null
    }
}

private data class ClearChoice(val history: Boolean, val cache: Boolean, val cookies: Boolean, val archive: Boolean) {
    val isEmpty: Boolean get() = !history && !cache && !cookies && !archive
}

private fun joinList(items: List<String>): String = items.joinToString("・")

private fun clearNames(choice: ClearChoice): List<String> = buildList {
    if (choice.history) add("履歴")
    if (choice.cache) add("キャッシュ")
    if (choice.cookies) add("Cookie")
    if (choice.archive) add("アーカイブ済みタブ")
}

private fun websiteDataIgnoresRange(choice: ClearChoice, range: ClearRange) = range != ClearRange.AllTime && (choice.cache || choice.cookies)

private fun clearTitle(choice: ClearChoice, range: ClearRange): String {
    if (!websiteDataIgnoresRange(choice, range)) return "${range.phrase}${joinList(clearNames(choice))}を削除しますか？"
    val websiteData = buildList {
        if (choice.cache) add("キャッシュ")
        if (choice.cookies) add("Cookie")
    }
    val allTime = "全期間の${joinList(websiteData)}"
    return if (choice.history) "${range.phrase}履歴と$allTimeを削除しますか？" else "${allTime}を削除しますか？"
}

private fun clearMessage(choice: ClearChoice) =
    if (choice.cookies) "ウェブサイトからサインアウトされます。開いているタブはそのまま残ります。" else "開いているタブとウェブサイトのサインイン状態はそのまま残ります。"

private fun clearFooter(choice: ClearChoice, range: ClearRange, syncOffered: Boolean): String {
    if (choice.isEmpty) return "削除する項目を選んでください。"
    val lines = mutableListOf<String>()
    if (choice.history) lines += if (syncOffered) "この端末の履歴を削除します。Mac の履歴はそのまま残ります。" else "この端末の履歴を削除します。"
    lines += if (choice.cookies) "Cookie を削除するとウェブサイトからサインアウトされます。" else "ウェブサイトにはサインインしたままになります。"
    if (websiteDataIgnoresRange(choice, range)) {
        val names = listOfNotNull(if (choice.cache) "キャッシュ" else null, if (choice.cookies) "Cookie とサイトデータ" else null)
        lines += "${joinList(names)}は全体のみ削除できるため、全期間分が削除されます。"
    }
    return lines.joinToString(" ")
}

@Composable
internal fun ClearDataPane(browser: Browser, syncOffered: Boolean, done: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val scope = rememberCoroutineScope()
    var range by remember { mutableStateOf(ClearRange.Today) }
    var history by remember { mutableStateOf(true) }
    var cache by remember { mutableStateOf(true) }
    var cookies by remember { mutableStateOf(false) }
    var archive by remember { mutableStateOf(false) }
    var clearing by remember { mutableStateOf(false) }
    var confirming by remember { mutableStateOf(false) }
    val choice = ClearChoice(history, cache, cookies, archive && range == ClearRange.AllTime)
    SettingsGroup {
        item { SettingsPickerRow("期間", ClearRange.entries.map { it to it.title }, range) { range = it } }
    }
    SettingsGroup(header = "削除する項目", footer = clearFooter(choice, range, syncOffered)) {
        item { SettingsToggleRow("履歴", history) { history = it } }
        item { SettingsToggleRow("キャッシュ", cache) { cache = it } }
        item { SettingsToggleRow("Cookie とサイトデータ", cookies) { cookies = it } }
        if (range == ClearRange.AllTime) item { SettingsToggleRow("アーカイブ済みタブ", archive) { archive = it } }
    }
    SettingsGroup {
        item { SettingsButtonRow("データを削除…", destructive = true, enabled = !choice.isEmpty, busy = clearing) { confirming = true } }
    }
    if (confirming) {
        AlertDialog(
            onDismissRequest = { confirming = false },
            title = { Text(clearTitle(choice, range)) },
            text = { Text(clearMessage(choice)) },
            confirmButton = {
                TextButton(onClick = {
                    confirming = false
                    clearing = true
                    val from = range.since(System.currentTimeMillis())
                    scope.launch {
                        val cleared = browser.clearBrowsingData(from, choice.history, choice.cookies, choice.cache)
                        if (choice.archive) browser.clearArchive()
                        clearing = false
                        browser.notice(if (cleared) "閲覧データを削除しました" else "一部の閲覧データを削除できませんでした")
                        done()
                    }
                }) { Text("データを削除", color = scheme.error) }
            },
            dismissButton = { TextButton(onClick = { confirming = false }) { Text("キャンセル") } },
        )
    }
}

private val aboutLinks = listOf(
    Triple("ardia.dev", "https://ardia.dev", ArdiaSymbols.globe to SettingsBadgeTints.teal),
    Triple("Release Notes", "https://ardia.dev/release-notes", ArdiaSymbols.sparkles to SettingsBadgeTints.purple),
    Triple("Source Code", "https://github.com/ardia-browser/ardia", ArdiaSymbols.chevronLeftForwardslashChevronRight to SettingsBadgeTints.blue),
)

@Composable
internal fun AboutPane(browser: Browser, syncOffered: Boolean, open: (SettingsPane) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.fillMaxWidth().padding(top = 12.dp, bottom = 8.dp), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(12.dp)) {
        ArdiaLogoMark(Modifier.size(88.dp))
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("Ardia", modifier = Modifier.semantics { heading() }, style = MaterialType.headlineMedium, color = scheme.onSurface)
            Text("バージョン ${BuildConfig.VERSION_NAME} (${BuildConfig.VERSION_CODE})", style = MaterialType.bodyMedium, color = scheme.onSurfaceVariant)
        }
    }
    if (AppUpdates.offered) AppUpdateGroup()
    SettingsGroup(footer = if (syncOffered) "アカウント不要。データはこの端末と指定した同期フォルダにのみ保存されます。" else "アカウント不要。データはこの端末内にのみ保存されます。") {
        aboutLinks.forEach { (title, url, badge) ->
            val (vector, tint) = badge
            item {
                SettingsNavRow(
                    title,
                    leading = { SettingsIconBadge(vector, tint) },
                    opensOutside = true,
                ) {
                    browser.closeSettings()
                    browser.openTab(url, TabOrigin.LINK, isPrivate = false)
                }
            }
        }
        item {
            SettingsNavRow(
                SettingsPane.Licenses.title,
                leading = { SettingsIconBadge(ArdiaSymbols.docText, SettingsBadgeTints.amber) },
            ) { open(SettingsPane.Licenses) }
        }
    }
}

private val openSourceLibraries = listOf(
    Triple("AndroidX & Jetpack Compose", "Apache-2.0", "https://developer.android.com/jetpack"),
    Triple("Kotlin & Coroutines", "Apache-2.0", "https://kotlinlang.org"),
    Triple("Rust Standard Library", "MIT / Apache-2.0", "https://www.rust-lang.org"),
    Triple("UniFFI", "MPL-2.0", "https://mozilla.github.io/uniffi-rs"),
    Triple("SQLite", "Public Domain", "https://www.sqlite.org"),
    Triple("OkHttp", "Apache-2.0", "https://square.github.io/okhttp"),
    Triple("RE2J", "BSD-3-Clause", "https://github.com/google/re2j"),
    Triple("Chromium / Android WebView", "BSD-3-Clause", "https://www.chromium.org"),
)

@Composable
internal fun LicensesPane(browser: Browser) {
    SettingsGroup(footer = "Ardia is built with these open source projects. Tap any entry to view its project page.") {
        openSourceLibraries.forEach { (name, license, url) ->
            item {
                SettingsNavRow(name, value = license, opensOutside = true) {
                    browser.closeSettings()
                    browser.openTab(url, TabOrigin.LINK, isPrivate = false)
                }
            }
        }
    }
}
