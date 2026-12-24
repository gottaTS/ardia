package com.ardia.android.ui

import android.text.format.DateUtils
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.ardia.android.browse.Browser
import com.ardia.android.filtering.AndroidBlocking
import com.ardia.android.theme.MaterialType
import com.ardia.blocking.FilterListAddress
import com.ardia.blocking.FilterListInfo
import com.ardia.blocking.FilterListState
import com.ardia.blocking.FilterListsState
import com.ardia.design.ArdiaSymbols
import com.ardia.mobile.TabOrigin
import kotlinx.coroutines.launch
import java.text.DateFormat
import java.text.NumberFormat
import java.util.Date
import com.ardia.design.Corners

internal data class ListFacts(val text: String, val isWarning: Boolean)

internal object FilterListWords {
    const val title = "フィルターリスト"
    const val updateNow = "今すぐ更新"
    const val updatingLists = "リストを更新中…"
    const val checkedWeekly = "毎週確認されます。"
    const val addList = "リストを追加…"
    const val addTitle = "リストを追加"
    const val add = "追加"
    const val addressLabel = "リストの URL"
    const val addressPlaceholder = "https://example.com/filters.txt"
    const val addressFooter = "Adblock Plus または uBlock Origin 形式。"
    const val myFilters = "マイフィルター"
    const val restore = "デフォルトに戻す…"
    const val restoreTitle = "フィルターリストをデフォルトに戻しますか？"
    const val restoreAction = "デフォルトに戻す"
    const val useList = "このリストを使用"
    const val onByDefault = "uBlock Origin でデフォルトで有効です。"
    const val couldNotUpdate = "このリストを更新できませんでした。"
    const val tryAgain = "再試行"
    const val unsupported = "一部のルールは Ardia が対応していない機能が必要です。"
    const val source = "ソース"
    const val visitWebsite = "リストのウェブサイトを開く"
    const val remove = "リストを削除…"
    const val removeTitle = "このリストを削除しますか？"
    const val removeMessage = "あとから再度追加できます。"
    const val removeAction = "リストを削除"
    const val removed = "このリストは削除されました。"
    const val apply = "適用"
    const val revert = "元に戻す"
    const val myFiltersPlaceholder = "||ads.example.com^\nexample.com##.newsletter-popup"
    const val myFiltersHelp = "||site.com^ でサイトをブロックします。site.com##.ad でページの一部を非表示にします。! で始まる行はコメントです。"
    const val filterSyntax = "フィルター構文"
    const val filterSyntaxUrl = "https://github.com/gorhill/uBlock/wiki/Static-filter-syntax"
    const val cancel = "キャンセル"

    private fun count(value: Int): String = NumberFormat.getIntegerInstance().format(value)

    private fun plural(value: Int, one: String, many: String): String = "${count(value)} ${if (value == 1) one else many}"

    fun rules(value: Int): String = "${count(value)} 件のルール"

    fun lists(value: Int): String = "${count(value)} 件のリスト"

    fun updated(at: Long?, now: Long, relative: (Long, Long) -> String): String = when {
        at == null -> "未更新"
        now - at < 60_000 -> "たった今更新"
        else -> "最終更新: ${relative(at, now)}"
    }

    fun listsStatus(state: FilterListsState, updating: Boolean, now: Long, relative: (Long, Long) -> String): String = when {
        updating -> "更新中…"
        state.isOffline -> "オフライン · ${updated(state.lastUpdated, now, relative)}"
        else -> updated(state.lastUpdated, now, relative)
    }

    fun facts(list: FilterListInfo, now: Long, relative: (Long, Long) -> String): ListFacts = when (list.state) {
        FilterListState.Downloading -> ListFacts("ダウンロード中…", false)
        FilterListState.Compiling -> ListFacts("コンパイル中…", false)
        is FilterListState.Failed -> ListFacts("更新できませんでした", true)
        FilterListState.TooLarge -> ListFacts("サイズが大きすぎるため使用できません", true)
        FilterListState.Offline -> ListFacts("${rules(list.ruleCount)} · 接続待ち", false)
        FilterListState.Ready ->
            if (!list.isEnabled && list.updatedAt == null) ListFacts("オンにするとダウンロードされます", false)
            else ListFacts("${rules(list.ruleCount)} · ${updated(list.updatedAt, now, relative)}", false)
    }

    fun status(list: FilterListInfo): String = when (list.state) {
        FilterListState.Downloading -> "ダウンロード中…"
        FilterListState.Compiling -> "コンパイル中…"
        is FilterListState.Failed -> "更新失敗"
        FilterListState.TooLarge -> "サイズ超過"
        FilterListState.Offline -> "オフライン"
        FilterListState.Ready -> if (list.isEnabled) "オン" else "オフ"
    }

    fun isBusy(list: FilterListInfo): Boolean = list.state == FilterListState.Downloading || list.state == FilterListState.Compiling

    fun restoreMessage(customLists: Int): String {
        if (customLists <= 0) return "uBlock Origin のデフォルトリストが再び有効になり、それ以外はオフになります。"
        return "uBlock Origin のデフォルトリストが再び有効になり、それ以外はオフになります。追加した ${count(customLists)} 件のリストは削除されます。"
    }

    fun myFiltersValue(ruleCount: Int): String = if (ruleCount == 0) "なし" else rules(ruleCount)

    fun myFiltersSummary(ruleCount: Int, skippedCount: Int, isTooLarge: Boolean, hasChanges: Boolean): String = when {
        hasChanges -> "変更はまだ適用されていません"
        isTooLarge -> "サイズが大きすぎるため使用できません"
        ruleCount == 0 && skippedCount == 0 -> "ルールはまだありません"
        skippedCount > 0 -> "${rules(ruleCount)} · ${count(skippedCount)} 件スキップ"
        else -> rules(ruleCount)
    }
}

internal object FilterListsNav {
    var shownId by mutableStateOf<String?>(null)
    var applying by mutableStateOf(false)
    var myFiltersDraft by mutableStateOf<String?>(null)
}

private val relativeTime: (Long, Long) -> String = { at, now -> DateUtils.getRelativeTimeSpanString(at, now, DateUtils.MINUTE_IN_MILLIS).toString() }

private fun openLink(browser: Browser, url: String) {
    browser.closeSettings()
    browser.openTab(url, TabOrigin.LINK, isPrivate = false)
}

@Composable
internal fun FilterListsRow(blocking: AndroidBlocking, open: () -> Unit) {
    val state by blocking.lists.state.collectAsState()
    SettingsNavRow(FilterListWords.title, value = NumberFormat.getIntegerInstance().format(state.enabledLists.size), onClick = open)
}

@Composable
internal fun FilterListsPane(blocking: AndroidBlocking, openList: (String) -> Unit, openMyFilters: () -> Unit) {
    val state by blocking.lists.state.collectAsState()
    val scope = rememberCoroutineScope()
    var refreshing by remember { mutableStateOf(false) }
    var adding by remember { mutableStateOf(false) }
    var restoring by remember { mutableStateOf(false) }
    val updating = refreshing || state.isUpdating
    val now = remember(state) { System.currentTimeMillis() }
    val scheme = MaterialTheme.colorScheme
    SettingsHero(FilterListWords.title, "${FilterListWords.lists(state.enabledLists.size)} · ${FilterListWords.rules(state.enabledRuleCount)}") {
        SettingsAvatarTile(ArdiaSymbols.shieldLefthalfFilled, side = SettingsLayout.heroTile)
    }
    Text(
        FilterListWords.listsStatus(state, updating, now, relativeTime),
        modifier = Modifier.fillMaxWidth().padding(horizontal = 24.dp),
        style = MaterialType.bodySmall,
        color = if (state.isOffline) scheme.error else scheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
    )
    SettingsGroup(footer = FilterListWords.checkedWeekly) {
        item {
            SettingsButtonRow(if (updating) FilterListWords.updatingLists else FilterListWords.updateNow, enabled = !updating, busy = updating) {
                refreshing = true
                scope.launch {
                    try {
                        blocking.updateNow()
                    } finally {
                        refreshing = false
                    }
                }
            }
        }
    }
    state.lists.groupBy { it.group }.forEach { (group, items) ->
        SettingsGroup(header = group.title) {
            items.forEach { list ->
                custom {
                    FilterListRow(list, now, open = { openList(list.id) }) { on -> blocking.lists.setEnabled(list.id, on) }
                }
            }
        }
    }
    SettingsGroup {
        item { SettingsButtonRow(FilterListWords.addList) { adding = true } }
        item { SettingsNavRow(FilterListWords.myFilters, value = FilterListWords.myFiltersValue(state.myFiltersResult.ruleCount), onClick = openMyFilters) }
    }
    SettingsGroup {
        item { SettingsButtonRow(FilterListWords.restore, destructive = true) { restoring = true } }
    }
    if (adding) AddFilterListDialog(blocking) { adding = false }
    if (restoring) {
        ConfirmDialog(FilterListWords.restoreTitle, FilterListWords.restoreMessage(state.customListCount), FilterListWords.restoreAction, close = { restoring = false }) {
            scope.launch { blocking.lists.resetToDefaults() }
        }
    }
}

@Composable
private fun FilterListRow(list: FilterListInfo, now: Long, open: () -> Unit, toggle: (Boolean) -> Unit) {
    val scheme = MaterialTheme.colorScheme
    val facts = FilterListWords.facts(list, now, relativeTime)
    Row(
        Modifier.fillMaxWidth().heightIn(min = 64.dp).padding(horizontal = SettingsLayout.rowInset, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f).clickable(role = Role.Button, onClick = open), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(list.title, style = MaterialType.bodyLarge, color = scheme.onSurface, maxLines = 2)
            Text(facts.text, style = MaterialType.bodyMedium, color = if (facts.isWarning) scheme.error else scheme.onSurfaceVariant)
        }
        if (FilterListWords.isBusy(list)) CircularProgressIndicator(Modifier.size(18.dp), color = scheme.onSurfaceVariant, strokeWidth = 2.dp)
        Box(Modifier.toggleable(list.isEnabled, role = Role.Switch, onValueChange = toggle)) { SettingsSwitch(list.isEnabled, enabled = true) }
    }
}

@Composable
internal fun FilterListPane(browser: Browser, id: String?, done: () -> Unit) {
    val blocking = browser.blocking
    val state by blocking.lists.state.collectAsState()
    val list = id?.let(state::list)
    val scope = rememberCoroutineScope()
    var removing by remember { mutableStateOf(false) }
    val scheme = MaterialTheme.colorScheme
    if (list == null) {
        SettingsGroup { item { SettingsNavRow(FilterListWords.removed) } }
        return
    }
    SettingsGroup(footer = if (list.isDefault) FilterListWords.onByDefault else null) {
        item { SettingsToggleRow(FilterListWords.useList, list.isEnabled) { blocking.lists.setEnabled(list.id, it) } }
    }
    val failure = list.state as? FilterListState.Failed
    if (failure != null) {
        SettingsGroup {
            item {
                SettingsNavRow(
                    failure.message.ifBlank { FilterListWords.couldNotUpdate },
                    leading = { Symbol(ArdiaSymbols.exclamationmarkTriangleFill, size = 22.dp, tint = scheme.error) },
                )
            }
            item { SettingsButtonRow(FilterListWords.tryAgain, enabled = !state.isUpdating) { scope.launch { blocking.updateNow() } } }
        }
    }
    SettingsGroup(footer = if (list.skippedCount > 0) FilterListWords.unsupported else null) {
        val numbers = NumberFormat.getIntegerInstance()
        item { SettingsNavRow("状態", value = FilterListWords.status(list)) }
        item {
            SettingsNavRow(
                "最終更新",
                value = list.updatedAt?.let { DateFormat.getDateTimeInstance(DateFormat.MEDIUM, DateFormat.SHORT).format(Date(it)) } ?: "未更新",
            )
        }
        item { SettingsNavRow("ルール数", value = numbers.format(list.ruleCount)) }
        item { SettingsNavRow("スキップ", value = numbers.format(list.skippedCount)) }
    }
    val sourceUrl = list.sourceUrl
    val supportUrl = list.supportUrl
    if (sourceUrl != null || supportUrl != null) {
        SettingsGroup(header = FilterListWords.source) {
            if (sourceUrl != null) item { SettingsNavRow(sourceUrl, opensOutside = true) { openLink(browser, sourceUrl) } }
            if (supportUrl != null) item { SettingsNavRow(FilterListWords.visitWebsite, opensOutside = true) { openLink(browser, supportUrl) } }
        }
    }
    if (list.isCustom) {
        SettingsGroup { item { SettingsButtonRow(FilterListWords.remove, destructive = true) { removing = true } } }
    }
    if (removing) {
        ConfirmDialog(FilterListWords.removeTitle, FilterListWords.removeMessage, FilterListWords.removeAction, close = { removing = false }) {
            blocking.lists.removeList(list.id)
            done()
        }
    }
}

@Composable
private fun AddFilterListDialog(blocking: AndroidBlocking, close: () -> Unit) {
    val scope = rememberCoroutineScope()
    var address by remember { mutableStateOf("") }
    var failure by remember { mutableStateOf<String?>(null) }
    var adding by remember { mutableStateOf(false) }
    val check = FilterListAddress.validate(address)
    val url = check.url
    val scheme = MaterialTheme.colorScheme
    val footer = failure ?: (check as? FilterListAddress.Validation.Invalid)?.message?.takeIf { address.isNotEmpty() } ?: FilterListWords.addressFooter
    val add = {
        if (url != null && !adding) {
            adding = true
            scope.launch {
                val refusal = blocking.lists.addList(url)
                adding = false
                if (refusal == null) close() else failure = refusal
            }
        }
    }
    AlertDialog(
        onDismissRequest = { if (!adding) close() },
        title = { Text(FilterListWords.addTitle) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = address,
                    onValueChange = {
                        address = it
                        failure = null
                    },
                    label = { Text(FilterListWords.addressLabel) },
                    placeholder = { Text(FilterListWords.addressPlaceholder) },
                    singleLine = true,
                    enabled = !adding,
                    keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Uri),
                )
                Text(footer, style = MaterialType.bodySmall, color = if (failure != null) scheme.error else scheme.onSurfaceVariant)
            }
        },
        confirmButton = {
            if (adding) {
                CircularProgressIndicator(Modifier.size(24.dp), color = scheme.onSurfaceVariant, strokeWidth = 2.dp)
            } else {
                TextButton(onClick = add, enabled = url != null) { Text(FilterListWords.add) }
            }
        },
        dismissButton = { TextButton(onClick = close, enabled = !adding) { Text(FilterListWords.cancel) } },
    )
}

@Composable
internal fun MyFiltersPane(browser: Browser) {
    val blocking = browser.blocking
    val state by blocking.lists.state.collectAsState()
    val applying = FilterListsNav.applying
    val saved = state.myFilters
    val text = FilterListsNav.myFiltersDraft ?: saved
    val changed = FilterListsNav.myFiltersDraft != null && FilterListsNav.myFiltersDraft != saved
    val scheme = MaterialTheme.colorScheme
    Column(Modifier.padding(horizontal = 16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = text,
            onValueChange = { FilterListsNav.myFiltersDraft = it },
            modifier = Modifier.fillMaxWidth().heightIn(min = 240.dp).clip(Corners.field).background(scheme.surfaceBright),
            placeholder = { Text(FilterListWords.myFiltersPlaceholder, fontFamily = FontFamily.Monospace) },
            textStyle = MaterialType.bodyMedium.copy(fontFamily = FontFamily.Monospace, color = scheme.onSurface),
            keyboardOptions = KeyboardOptions(autoCorrectEnabled = false, keyboardType = KeyboardType.Ascii),
            enabled = !applying,
            colors = TextFieldDefaults.colors(focusedContainerColor = Color.Transparent, unfocusedContainerColor = Color.Transparent, disabledContainerColor = Color.Transparent),
        )
        Text(
            FilterListWords.myFiltersSummary(state.myFiltersResult.ruleCount, state.myFiltersResult.skippedCount, state.myFiltersResult.isTooLarge, changed),
            style = MaterialType.bodySmall,
            color = if (changed) scheme.primary else scheme.onSurfaceVariant,
        )
        Text(FilterListWords.myFiltersHelp, style = MaterialType.bodySmall, color = scheme.onSurfaceVariant)
    }
    SettingsGroup {
        item {
            SettingsButtonRow(FilterListWords.apply, enabled = changed, busy = applying) {
                FilterListsNav.applying = true
                blocking.applyMyFilters(text) { applied ->
                    if (applied && FilterListsNav.myFiltersDraft == text) FilterListsNav.myFiltersDraft = null
                    FilterListsNav.applying = false
                }
            }
        }
        item { SettingsButtonRow(FilterListWords.revert, enabled = changed && !applying) { FilterListsNav.myFiltersDraft = null } }
    }
    SettingsGroup {
        item { SettingsNavRow(FilterListWords.filterSyntax, opensOutside = true) { openLink(browser, FilterListWords.filterSyntaxUrl) } }
    }
}

@Composable
private fun ConfirmDialog(title: String, message: String, action: String, close: () -> Unit, run: () -> Unit) {
    val scheme = MaterialTheme.colorScheme
    AlertDialog(
        onDismissRequest = close,
        title = { Text(title) },
        text = { Text(message) },
        confirmButton = {
            TextButton(onClick = {
                close()
                run()
            }) { Text(action, color = scheme.error) }
        },
        dismissButton = { TextButton(onClick = close) { Text(FilterListWords.cancel) } },
    )
}
