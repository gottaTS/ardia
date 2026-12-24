package com.ardia.android.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.unit.dp
import com.ardia.android.browse.SitePermissions
import com.ardia.phone.SiteCapability
import com.ardia.phone.SiteGrant

internal object SitePermissionWords {
    const val header = "権限"
    const val footer = "カメラ・マイク・位置情報の使用を許可したサイトです。シークレットタブで許可した内容はタブを閉じると消去されます。"
    const val revokeAll = "すべて取り消す"
    const val cancel = "キャンセル"

    fun name(capability: SiteCapability): String = when (capability) {
        SiteCapability.Camera -> "カメラ"
        SiteCapability.Microphone -> "マイク"
        SiteCapability.Location -> "位置情報"
    }

    fun summary(capabilities: Collection<SiteCapability>): String {
        val names = capabilities.sortedBy { it.ordinal }.map(::name)
        return names.joinToString("・")
    }

    fun allowed(capabilities: Collection<SiteCapability>): String = "許可済み: ${summary(capabilities)}"

    fun revoke(capabilities: Collection<SiteCapability>): String = if (capabilities.size > 1) revokeAll else "${summary(capabilities)}を取り消す"

    fun revokeOne(capability: SiteCapability): String = "${name(capability)}を取り消す"
}

@Composable
internal fun SitePermissionsGroup(permissions: SitePermissions) {
    val grants by permissions.grants.collectAsState()
    if (grants.isEmpty()) return
    var asking by remember { mutableStateOf<SiteGrant?>(null) }
    SettingsGroup(header = SitePermissionWords.header, footer = SitePermissionWords.footer) {
        grants.forEach { grant ->
            item {
                SettingsNavRow(
                    grant.host,
                    detail = SitePermissionWords.summary(grant.permissions),
                    leading = { Favicon(null, grant.origin, size = 28.dp) },
                ) { asking = grant }
            }
        }
    }
    asking?.let { grant -> RevokeSiteDialog(grant, permissions) { asking = null } }
}

@Composable
private fun RevokeSiteDialog(grant: SiteGrant, permissions: SitePermissions, close: () -> Unit) {
    val kinds = grant.permissions.sortedBy { it.ordinal }
    AlertDialog(
        onDismissRequest = close,
        title = { Text(grant.host) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(SitePermissionWords.allowed(kinds))
                if (kinds.size > 1) {
                    kinds.forEach { kind ->
                        TextButton(onClick = {
                            close()
                            permissions.revoke(grant.origin, kind)
                        }) { Text(SitePermissionWords.revokeOne(kind), color = MaterialTheme.colorScheme.error) }
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                close()
                permissions.revoke(grant.origin)
            }) { Text(SitePermissionWords.revoke(kinds), color = MaterialTheme.colorScheme.error) }
        },
        dismissButton = { TextButton(onClick = close) { Text(SitePermissionWords.cancel) } },
    )
}
