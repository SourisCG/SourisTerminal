# SourisTerminal PowerShell 7 (pwsh) & Windows PowerShell 5.1 integration.
# Loaded after user profile without modifying $PROFILE and without clobbering
# user PSReadLine key bindings.

if ($global:__SourisIntegrationLoaded) {
    return
}
$global:__SourisIntegrationLoaded = $true

if (-not $env:SOURIS_SKIP_USER_RC) {
    $profileFiles = @()
    if ($PROFILE) {
        foreach ($prop in @('AllUsersAllHosts', 'AllUsersCurrentHost', 'CurrentUserAllHosts', 'CurrentUserCurrentHost')) {
            try {
                $candidate = $PROFILE.$prop
                if ($candidate) { $profileFiles += $candidate }
            } catch { }
        }
    }
    $seen = @{}
    foreach ($file in $profileFiles) {
        if ($file -and -not $seen.ContainsKey($file) -and (Test-Path -LiteralPath $file)) {
            $seen[$file] = $true
            try { . $file } catch { }
        }
    }
}

$script:Esc = [char]27
$script:Bel = [char]7
$script:ShellFlavor = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh' } else { 'powershell' }
$script:HasCommandRun = $false
$script:OrigPrompt = $function:prompt
$script:OrigPSConsoleHostReadLine = if (Test-Path Function:PSConsoleHostReadLine) { $function:PSConsoleHostReadLine } else { $null }

function global:prompt {
    $lastSuccess = $?
    $lastExit = $global:LASTEXITCODE
    $exitCode = if ($lastSuccess) { 0 } elseif ($null -ne $lastExit -and $lastExit -ne 0) { [int]$lastExit } else { 1 }

    $out = ''
    if ($script:HasCommandRun) {
        $out += "$($script:Esc)]133;D;$exitCode$($script:Bel)"
    }
    $script:HasCommandRun = $true

    $out += "$($script:Esc)]7337;shell=$($script:ShellFlavor)$($script:Bel)"
    $out += "$($script:Esc)]7337;ps2=0$($script:Bel)"

    try {
        $loc = (Get-Location).ProviderPath
        if ($loc) {
            $uriPath = $loc.Replace('%', '%25').Replace(' ', '%20').Replace(';', '%3B').Replace('\', '/')
            if (-not $uriPath.StartsWith('/')) { $uriPath = '/' + $uriPath }
            $out += "$($script:Esc)]7;file://localhost$uriPath$($script:Bel)"
        }
    } catch { }

    $out += "$($script:Esc)]133;A$($script:Bel)"
    if ($script:OrigPrompt) {
        try {
            $promptText = & $script:OrigPrompt
            if ($null -ne $promptText) {
                if ($promptText -is [array]) { $out += ($promptText -join '') } else { $out += [string]$promptText }
            }
        } catch { $out += "PS $($executionContext.SessionState.Path.CurrentLocation)> " }
    } else {
        $out += "PS $($executionContext.SessionState.Path.CurrentLocation)> "
    }
    $out += "$($script:Esc)]133;B$($script:Bel)"
    return $out
}

# Wrap PSConsoleHostReadLine (provided by PSReadLine) without replacing any key
# binding. This fires after the user accepts a line and before execution begins.
if ($script:OrigPSConsoleHostReadLine) {
    function global:PSConsoleHostReadLine {
        $line = & $script:OrigPSConsoleHostReadLine
        if ($null -ne $line) {
            $joined = if ($line -is [array]) { $line -join ' ' } else { [string]$line }
            if ($joined.Length -gt 0) {
                $clean = ($joined -replace "[\r\n\x1b\x07]", ' ')
                [Console]::Out.Write("$($script:Esc)]133;C;cmdline=$clean$($script:Bel)")
            }
        }
        return $line
    }
} else {
    # Fallback for hosts without PSReadLine (e.g. minimal Windows PowerShell 5.1):
    # emit no C marker; the terminal automatically recovers raw mode when the next
    # prompt arrives.
}
