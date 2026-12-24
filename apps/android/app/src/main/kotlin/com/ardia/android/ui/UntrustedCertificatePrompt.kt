package com.ardia.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.MutableState
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import com.ardia.browser.Page

object UntrustedCertificateWords {
    const val SHOW_DETAILS = "詳細を表示"
    const val CLOSE = "閉じる"
    const val CANCEL = "キャンセル"
    const val VISIT = "ウェブサイトを表示"
    const val VISIT_TITLE = "このウェブサイトを表示しますか？"
    const val DETAILS = "証明書の有効性に問題があるウェブサイトにアクセスしようとすると、Ardia が警告を表示します。サイトの設定ミスや、接続が第三者によって侵害されている可能性があります。"
    const val VISIT_MESSAGE = "この接続は保護されていないため、送受信する情報や閲覧する内容が第三者に読み取られたり改ざんされたりする恐れがあります。"
}

class DismissedCertificates(private val kept: MutableState<List<String>>) {
    operator fun contains(token: String): Boolean = token in kept.value

    fun dismiss(token: String) {
        if (token !in kept.value) kept.value = (kept.value + token).takeLast(KEPT)
    }

    private companion object {
        const val KEPT = 32
    }
}

@Composable
fun rememberDismissedCertificates(): DismissedCertificates {
    val kept = rememberSaveable { mutableStateOf(emptyList<String>()) }
    return remember(kept) { DismissedCertificates(kept) }
}

@Composable
fun UntrustedCertificatePrompt(page: Page, dismissed: DismissedCertificates) {
    val context = LocalContext.current
    val failure = page.state.collectAsState().value.failure ?: return
    val token = failure.certificateVisitToken ?: return
    if (token in dismissed) return
    var showsDetails by remember(token) { mutableStateOf(false) }
    val close = { dismissed.dismiss(token) }
    val title = remember(token) { runCatching { failure.title(context) }.getOrDefault("") }
    val message = remember(token) { runCatching { failure.message(context) }.getOrDefault("") }
    if (!showsDetails) {
        AlertDialog(
            onDismissRequest = close,
            title = { Text(title) },
            text = { Text(message) },
            confirmButton = { TextButton(onClick = close) { Text(UntrustedCertificateWords.CLOSE) } },
            dismissButton = { TextButton(onClick = { showsDetails = true }) { Text(UntrustedCertificateWords.SHOW_DETAILS) } },
        )
        return
    }
    AlertDialog(
        onDismissRequest = close,
        title = { Text(UntrustedCertificateWords.VISIT_TITLE) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(UntrustedCertificateWords.DETAILS)
                Text(UntrustedCertificateWords.VISIT_MESSAGE)
            }
        },
        confirmButton = { TextButton(onClick = close) { Text(UntrustedCertificateWords.CANCEL) } },
        dismissButton = {
            TextButton(onClick = {
                close()
                page.visitDespiteCertificate(token)
            }) { Text(UntrustedCertificateWords.VISIT, color = MaterialTheme.colorScheme.error) }
        },
    )
}
