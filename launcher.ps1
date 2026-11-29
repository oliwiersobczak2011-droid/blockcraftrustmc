# Blockcraft launcher: downloads finished builds from GitHub and starts the game.
# Keep this file plain ASCII so Windows PowerShell 5.1 reads it correctly.
param([switch]$HideConsole)

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
[System.Windows.Forms.Application]::EnableVisualStyles()
$tls = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
[Net.ServicePointManager]::SecurityProtocol = $tls

$agent = 'Blockcraft-Launcher'
$zipName = 'blockcraft-windows.zip'

# In the project folder the game lives in dist. Anywhere else it is right here.
$root = $PSScriptRoot
if (Test-Path -LiteralPath (Join-Path $PSScriptRoot 'Cargo.toml')) {
    $root = Join-Path $PSScriptRoot 'dist'
}
New-Item -ItemType Directory -Force -Path $root | Out-Null

$exe = Join-Path $root 'blockcraft.exe'
$oldExe = Join-Path $root 'blockcraft.old.exe'
$versionFile = Join-Path $root 'version.txt'
$configFile = Join-Path $root 'launcher.cfg'

$script:latest = $null
$script:busy = $false

# Accepts "owner/name" or a github.com address. Returns '' if it is neither.
function ConvertTo-RepoName([string]$text) {
    $name = $text.Trim()
    $name = $name -replace '^(https?://)?(www\.)?github\.com/', ''
    $name = $name.TrimEnd('/') -replace '\.git$', ''
    if ($name -match '^[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+$') { return $name }
    return ''
}

# The saved repository, or the one the project folder was published to.
function Read-Repo {
    if (Test-Path -LiteralPath $configFile) {
        $saved = Get-Content -LiteralPath $configFile -TotalCount 1
        if ($saved) { return ConvertTo-RepoName $saved }
    }
    $gitConfig = Join-Path $PSScriptRoot '.git\config'
    if (Test-Path -LiteralPath $gitConfig) {
        foreach ($line in Get-Content -LiteralPath $gitConfig) {
            if ($line -match 'url\s*=.*github\.com[:/](\S+)') {
                return ConvertTo-RepoName $Matches[1]
            }
        }
    }
    return ''
}

function Get-InstalledVersion {
    if (-not (Test-Path -LiteralPath $exe)) { return '' }
    if (Test-Path -LiteralPath $versionFile) {
        $saved = Get-Content -LiteralPath $versionFile -TotalCount 1
        if ($saved) { return $saved.Trim() }
    }
    return 'built on this PC'
}

function Show-Status([string]$text) {
    $statusLabel.Text = $text
    $statusLabel.Refresh()
}

function Update-Window {
    $installed = Get-InstalledVersion
    if ($installed) {
        $installedLabel.Text = "Installed: $installed"
        $updateButton.Text = 'Update'
    } else {
        $installedLabel.Text = 'Installed: nothing yet'
        $updateButton.Text = 'Install'
    }
    if ($script:latest) {
        $latestLabel.Text = "Latest: $($script:latest.tag_name)"
    } else {
        $latestLabel.Text = 'Latest: unknown'
    }
    $idle = -not $script:busy
    $playButton.Enabled = $idle -and [bool]$installed
    $updateButton.Enabled = $idle -and [bool]$script:latest -and
        ($script:latest.tag_name -ne $installed)
    $checkButton.Enabled = $idle
    $saveButton.Enabled = $idle
}

# Runs one job at a time and shows any error in the window.
function Invoke-Job([scriptblock]$job) {
    if ($script:busy) { return }
    $script:busy = $true
    Update-Window
    try {
        & $job
    } catch {
        Show-Status $_.Exception.Message
    } finally {
        $script:busy = $false
        Update-Window
    }
}

function Find-LatestBuild {
    $script:latest = $null
    $repo = ConvertTo-RepoName $repoBox.Text
    if (-not $repo) {
        Show-Status 'To get updates, type your GitHub repository below (owner/name) and press Save.'
        return
    }
    Show-Status 'Checking for updates...'
    try {
        $script:latest = Invoke-RestMethod -UserAgent $agent -TimeoutSec 15 `
            -Uri "https://api.github.com/repos/$repo/releases/latest"
    } catch {
        $code = 0
        if ($_.Exception.Response) { $code = [int]$_.Exception.Response.StatusCode }
        if ($code -eq 404) {
            Show-Status 'No finished build found. Wait for GitHub to finish, and check that the repository is public and spelled correctly.'
        } elseif ($code -eq 403 -or $code -eq 429) {
            Show-Status 'GitHub is refusing more checks for now. Try again later.'
        } else {
            Show-Status "Could not check for updates: $($_.Exception.Message)"
        }
        return
    }
    Set-Content -LiteralPath $configFile -Value $repo -Encoding ASCII
    if ($script:latest.tag_name -eq (Get-InstalledVersion)) {
        Show-Status 'You have the latest build.'
    } else {
        Show-Status 'A new build is ready.'
    }
}

# Downloads a file while keeping the window responsive.
function Save-Download([string]$url, [string]$path, [long]$size) {
    $client = New-Object System.Net.WebClient
    $client.Headers.Add('User-Agent', $agent)
    try {
        $task = $client.DownloadFileTaskAsync([Uri]$url, $path)
        while (-not $task.IsCompleted) {
            if ($size -gt 0 -and (Test-Path -LiteralPath $path)) {
                $done = (Get-Item -LiteralPath $path).Length
                Show-Status ('Downloading... {0}%' -f [int][Math]::Floor(100 * $done / $size))
            }
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 50
        }
        if ($task.IsFaulted) { throw $task.Exception.GetBaseException() }
        if ($task.IsCanceled) { throw 'The download was cancelled.' }
    } finally {
        $client.Dispose()
    }
}

function Assert-GameClosed {
    if (Get-Process -Name 'blockcraft' -ErrorAction SilentlyContinue) {
        throw 'Close the game first, then try again.'
    }
}

function Install-LatestBuild {
    Assert-GameClosed
    $tag = $script:latest.tag_name
    $asset = $script:latest.assets | Where-Object { $_.name -eq $zipName } | Select-Object -First 1
    if (-not $asset) { throw "Build $tag has no $zipName file." }

    $work = Join-Path ([IO.Path]::GetTempPath()) ('blockcraft-update-' + [Guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $work | Out-Null
    try {
        $zip = Join-Path $work $zipName
        Show-Status 'Downloading...'
        Save-Download $asset.browser_download_url $zip $asset.size
        if ((Get-Item -LiteralPath $zip).Length -ne $asset.size) {
            throw 'The download is incomplete. Try again.'
        }
        if ($asset.digest -like 'sha256:*') {
            $hash = (Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash
            if ($asset.digest -ne "sha256:$hash") { throw 'The download is damaged. Try again.' }
        }

        Show-Status 'Installing...'
        $unpacked = Join-Path $work 'files'
        Expand-Archive -LiteralPath $zip -DestinationPath $unpacked
        $newExe = Join-Path $unpacked 'blockcraft.exe'
        if (-not (Test-Path -LiteralPath $newExe)) { throw 'The build has no blockcraft.exe.' }
        Assert-GameClosed

        # Only missing textures and sounds are added, so your own are never
        # replaced. Saves and settings are not touched at all.
        foreach ($kind in 'textures', 'sounds') {
            $source = Join-Path $unpacked "data\$kind"
            if (-not (Test-Path -LiteralPath $source)) { continue }
            $folder = Join-Path $root "data\$kind"
            New-Item -ItemType Directory -Force -Path $folder | Out-Null
            foreach ($file in Get-ChildItem -LiteralPath $source -File) {
                # A sound of your own also counts with the other file ending.
                $names = @($file.Name)
                if ($kind -eq 'sounds') { $names = "$($file.BaseName).wav", "$($file.BaseName).ogg" }
                $taken = $names | Where-Object { Test-Path -LiteralPath (Join-Path $folder $_) }
                if (-not $taken) {
                    Copy-Item -LiteralPath $file.FullName -Destination (Join-Path $folder $file.Name)
                }
            }
        }

        # Keep the previous exe in case the new one does not work.
        if (Test-Path -LiteralPath $exe) {
            Copy-Item -LiteralPath $exe -Destination $oldExe -Force
        }
        Copy-Item -LiteralPath $newExe -Destination $exe -Force
        Set-Content -LiteralPath $versionFile -Value $tag -Encoding ASCII
        Show-Status "Installed $tag. Press Play."
    } finally {
        Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
    }
}

function Hide-Console {
    try {
        $console = Add-Type -Name Console -Namespace Blockcraft -PassThru -MemberDefinition @'
[DllImport("kernel32.dll")] public static extern IntPtr GetConsoleWindow();
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int command);
'@
        [void]$console::ShowWindow($console::GetConsoleWindow(), 0)
    } catch {
        # Not important: the console window just stays open.
    }
}

$form = New-Object System.Windows.Forms.Form
$form.Text = 'Blockcraft Launcher'
$form.ClientSize = New-Object System.Drawing.Size(440, 366)
$form.FormBorderStyle = 'FixedSingle'
$form.MaximizeBox = $false
$form.StartPosition = 'CenterScreen'
$form.Font = New-Object System.Drawing.Font('Segoe UI', 10)

function Add-Control($type, [string]$text, [int]$x, [int]$y, [int]$width, [int]$height) {
    $control = New-Object "System.Windows.Forms.$type"
    $control.Text = $text
    $control.SetBounds($x, $y, $width, $height)
    $form.Controls.Add($control)
    return $control
}

$title = Add-Control 'Label' 'BLOCKCRAFT' 0 0 440 70
$title.Font = New-Object System.Drawing.Font('Segoe UI', 22, [System.Drawing.FontStyle]::Bold)
$title.TextAlign = 'MiddleCenter'
$title.BackColor = [System.Drawing.Color]::FromArgb(52, 101, 46)
$title.ForeColor = [System.Drawing.Color]::White

$installedLabel = Add-Control 'Label' '' 20 84 400 22
$latestLabel = Add-Control 'Label' '' 20 108 400 22
$statusLabel = Add-Control 'Label' '' 20 138 400 48
$playButton = Add-Control 'Button' 'Play' 20 192 195 48
$updateButton = Add-Control 'Button' 'Update' 225 192 195 48
$playButton.Font = New-Object System.Drawing.Font('Segoe UI', 13, [System.Drawing.FontStyle]::Bold)
$updateButton.Font = $playButton.Font
$checkButton = Add-Control 'Button' 'Check again' 20 248 195 32
$folderButton = Add-Control 'Button' 'Open game folder' 225 248 195 32
$null = Add-Control 'Label' 'GitHub repository (owner/name):' 20 296 400 22
$repoBox = Add-Control 'TextBox' '' 20 322 305 26
$saveButton = Add-Control 'Button' 'Save' 335 320 85 29

$playButton.Add_Click({
    try {
        Start-Process -FilePath $exe -WorkingDirectory $root
        $form.Close()
    } catch {
        Show-Status "Could not start the game: $($_.Exception.Message)"
    }
})
$updateButton.Add_Click({ Invoke-Job { Install-LatestBuild } })
$checkButton.Add_Click({ Invoke-Job { Find-LatestBuild } })
$folderButton.Add_Click({ Invoke-Item -LiteralPath $root })
$saveButton.Add_Click({
    Invoke-Job {
        $repo = ConvertTo-RepoName $repoBox.Text
        if (-not $repo) { throw 'Type it like this: yourname/blockcraft' }
        $repoBox.Text = $repo
        Set-Content -LiteralPath $configFile -Value $repo -Encoding ASCII
        Find-LatestBuild
    }
})

# Closing is blocked while a download or install is running.
$form.Add_FormClosing({
    param($source, $closing)
    if ($script:busy) { $closing.Cancel = $true }
})
$form.Add_Shown({
    if ($HideConsole) { Hide-Console }
    $form.Activate()
    $form.Refresh()
    Invoke-Job { Find-LatestBuild }
})

$repoBox.Text = Read-Repo
Update-Window
[void]$form.ShowDialog()
$form.Dispose()
