# SourisTerminal PowerShell 7 (pwsh) & Windows PowerShell 5.1 integration.
# Dot-sourced into the global scope with -NoProfile so user profiles are loaded
# exactly once here without modifying $PROFILE or clobbering PSReadLine bindings.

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

$global:__SourisEsc = [char]27
$global:__SourisBel = [char]7
$global:__SourisShellFlavor = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh' } else { 'powershell' }
$global:__SourisHasCommandRun = $false
$global:__SourisOrigPrompt = if (Test-Path Function:prompt) { $function:prompt } else { $null }
$global:__SourisOrigPSConsoleHostReadLine = $null
$global:__SourisReadLineHookInstalled = $false

function global:__SourisInstallReadLineHook {
    if ($global:__SourisReadLineHookInstalled) {
        return
    }
    if (-not (Test-Path Function:PSConsoleHostReadLine)) {
        try {
            Import-Module PSReadLine -ErrorAction SilentlyContinue
        } catch { }
    }
    if (-not (Test-Path Function:PSConsoleHostReadLine)) {
        return
    }
    $current = $function:PSConsoleHostReadLine
    if ($null -eq $current) {
        return
    }
    if ($current.ToString().Contains('__SourisOrigPSConsoleHostReadLine')) {
        $global:__SourisReadLineHookInstalled = $true
        return
    }
    $global:__SourisOrigPSConsoleHostReadLine = $current
    $global:__SourisReadLineHookInstalled = $true
    function global:PSConsoleHostReadLine {
        $line = & $global:__SourisOrigPSConsoleHostReadLine
        if ($null -ne $line) {
            $joined = if ($line -is [array]) { $line -join ' ' } else { [string]$line }
            if ($joined.Length -gt 0) {
                $clean = ($joined -replace '[\r\n\x1b\x07]', ' ')
                [Console]::Out.Write("$($global:__SourisEsc)]133;C;cmdline=$clean$($global:__SourisBel)")
            }
        }
        return $line
    }
}

function global:prompt {
    __SourisInstallReadLineHook
    $lastSuccess = $?
    $lastExit = $global:LASTEXITCODE
    $exitCode = if ($lastSuccess) { 0 } elseif ($null -ne $lastExit -and $lastExit -ne 0) { [int]$lastExit } else { 1 }

    $out = ''
    if ($global:__SourisHasCommandRun) {
        $out += "$($global:__SourisEsc)]133;D;$exitCode$($global:__SourisBel)"
    }
    $global:__SourisHasCommandRun = $true

    $out += "$($global:__SourisEsc)]7337;shell=$($global:__SourisShellFlavor)$($global:__SourisBel)"
    $out += "$($global:__SourisEsc)]7337;ps2=0$($global:__SourisBel)"

    try {
        $loc = (Get-Location).ProviderPath
        if ($loc) {
            $uriPath = $loc.Replace('%', '%25').Replace(' ', '%20').Replace(';', '%3B').Replace('\', '/')
            if (-not $uriPath.StartsWith('/')) { $uriPath = '/' + $uriPath }
            $out += "$($global:__SourisEsc)]7;file://localhost$uriPath$($global:__SourisBel)"
        }
    } catch { }

    $out += "$($global:__SourisEsc)]133;A$($global:__SourisBel)"
    if ($global:__SourisOrigPrompt) {
        try {
            $promptText = & $global:__SourisOrigPrompt
            if ($null -ne $promptText) {
                if ($promptText -is [array]) { $out += ($promptText -join '') } else { $out += [string]$promptText }
            }
        } catch { $out += "PS $($executionContext.SessionState.Path.CurrentLocation)> " }
    } else {
        $out += "PS $($executionContext.SessionState.Path.CurrentLocation)> "
    }
    $out += "$($global:__SourisEsc)]133;B$($global:__SourisBel)"
    return $out
}

__SourisInstallReadLineHook
