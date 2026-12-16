# Inno Setup script rewriting shared by packaging and its tests.

function Add-LegacyShortcutInstallDeletes([string] $Text) {
    # eBIRForms 1.0.1 was per-user and could create exactly these two shortcuts:
    # the Start-menu entry always, and the desktop entry only when the user asked
    # for it. Delete those exact files during an upgrade, never a wildcard or a
    # user-created shortcut with any other name.
    $entries = @(
        'Type: files; Name: "{userprograms}\eBIRForms.lnk"',
        'Type: files; Name: "{userdesktop}\eBIRForms.lnk"'
    )
    $newline = if ($Text.Contains("`r`n")) { "`r`n" } else { "`n" }
    $insert = $entries -join $newline
    if ($Text.Contains('[InstallDelete]')) {
        return $Text.Replace('[InstallDelete]', '[InstallDelete]' + $newline + $insert)
    }
    return $Text + $newline + '[InstallDelete]' + $newline + $insert + $newline
}
