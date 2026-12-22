#!/bin/bash
A=crates/ardia-app/src
one() { f=$1; e=$2; n=$3; cp "$f" /tmp/keep; perl -0pi -e "$e" "$f"; cmp -s "$f" /tmp/keep && echo "NOOP $n"; touch "$f"; echo "== revert $n"
cargo test -p ardia-app --lib -- held_windows release_notes_after_an_update a_page_sync_opens_a_window 2>&1 | grep -a "^test .*FAILED\|^test result\|^error\|panicked" -A2 | cut -c1-200 | head -14; cp /tmp/keep "$f"; touch "$f"; }
one $A/held_windows.rs 's/if held\.is_empty\(\) \{\n            return state;/if true {\n            return state;/' hiding
one $A/auto_clean_up.rs 's/if app\.holds_windows\(\)/if false \&\& app.holds_windows()/' clean-up-waits
one $A/coordinator/ui_host.rs 's/self\.show_held_windows_clicked_into\(&action\);//' clicked-into
one $A/app_commands.rs 's/if self\.holds_windows\(\)/if false \&\& self.holds_windows()/' release-notes-wait
one $A/coordinator/dispatch.rs 's/self\.show_held_windows_focused_by\(&action\);//g' focus-shows-them
one $A/sync_engine/host.rs 's/self\.dispatch_from_sync\(action\)/self.dispatch_action(action)/' sync-window-waits
one $A/held_windows.rs 's/let outcome = self\.dispatch_action\(action\);\n        FROM_SYNC/let outcome = self.dispatch_to_store(action);\n        FROM_SYNC/' sync-goes-through-the-gate
one $A/held_windows.rs 's/Action::ActivateTab \{ tab \} if self\.holds_windows\(\)/Action::ActivateTab { tab } if false \&\& self.holds_windows()/' switch-after-launch-tab-closed
one $A/held_windows.rs 's/if shown\.windows\.values\(\)/if false \&\& shown.windows.values()/' new-window-shows-them
one $A/held_windows.rs 's/if !from_sync \&\& self\.switched/if false \&\& self.switched/' switching-shows-them
one $A/held_windows.rs 's/if !from_sync \&\& self\.switched/if self.switched/' sync-never-shows-them
