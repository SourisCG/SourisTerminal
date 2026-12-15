# SourisTerminal PowerShell 7 (pwsh) & Windows PowerShell 5.1 integration.
# Loaded after user profile without modifying $PROFILE.

if ($global:__SourisIntegrationLoaded) {
    return
}
$global:__SourisIntegrationLoaded = $true

if (-not $env:SOURIS_SKIP_USER_RC) {
    if ($PROFILE -and (Test-Path -LiteralPath $PROFILE)) {
        . $PROFILE
    }
}

$script:Esc = [char]27
$script:Bel = [char]7
$script:ShellFlavor = if ($PSVersionTable.PSEdition -eq 'Core') { 'pwsh' } else { 'powershell' }
$script:HasCommandRun = $false

$script:OrigPrompt = $function:prompt

function global:prompt {
    $lastSuccess = $?
    $exitCode = if ($lastSuccess) {
        0
    } elseif ($null -ne $global:LASTEXITCODE -and $global:LASTEXITCODE -ne 0) {
        [int]$global:LASTEXITCODE
    } else {
        1
    }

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
            $uriPath = $loc.Replace('\', '/').Replace('%', '%25').Replace(' ', '%20')
            if (-not $uriPath.StartsWith('/')) { $uriPath = '/' + $uriPath }
            $out += "$($script:Esc)]7;file://localhost$uriPath$($script:Bel)"
        }
    } catch { }

    $out += "$($script:Esc)]133;A$($script:Bel)"
    if ($script:OrigPrompt) {
        $out += (& $script:OrigPrompt)
    } else {
        $out += "PS $($executionContext.SessionState.Path.CurrentLocation)> "
    }
    $out += "$($script:Esc)]133;B$($script:Bel)"
    return $out
}

# Attach pre-exec OSC 133;C hook via PSReadLine when available (works in pwsh & PS 5.1).
if (Get-Module -Name PSReadLine -ErrorAction SilentlyContinue) {
    try {
        Set-PSReadLineKeyHandler -Key Enter -ScriptBlock {
            $line = $null
            $cursor = $null
            [Microsoft.PowerShell.PSConsoleReadLine]::GetBufferState([ref]$line, [ref]$cursor)
            $clean = ''
            if ($line) {
                $clean = ($line -replace "[\r\n\x1b]", ' ')
            }
            [Console]::Write("$([char]27)]133;C;cmdline=$clean$([char]7)")
            [Microsoft.PowerShell.PSConsoleReadLine]::AcceptLine()
        }
    } catch { }
}
