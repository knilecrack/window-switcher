$command = "window-switcher"
$repo = "knilecrack/$command"
$url = "https://github.com/$repo"

if ($env:OS -like "Windows*") {
    $os = "windows"
}
else {
    Write-Error "Unsupported operating system. Only Windows is currently supported."
    exit 1
}

if ($env:PROCESSOR_ARCHITECTURE -eq "x86") {
    $arch = "32"
}
elseif ($env:PROCESSOR_ARCHITECTURE -eq "AMD64") {
    $arch = "64"
}
elseif ($env:PROCESSOR_ARCHITECTURE -eq "ARM64") {
    $arch = "arm64"
}
else {
    Write-Error "Unsupported architecture."
    exit 1
}

$target = "$os-$arch"

$tag = Invoke-RestMethod -Uri "https://api.github.com/repos/$repo/releases/latest" | select -Expand tag_name

# $dest = "C:\Users\$env:USERNAME\AppData\Local\Programs\$command"

# Install to a fixed location to avoid issues with PATH length limits
# and create a symlink in the WinGet links folder for easy access.
$dest = "c:\tools\window-switcher"

# Ensure destination directory exists
New-Item -ItemType Directory -Path $dest -force | Out-Null


$linkDestination = "c:\users\$env:USERNAME\appdata\local\microsoft\WinGet\Links\$command.exe"

$archive = "$url/releases/download/$tag/$command-$tag-$target.zip"

$outfile = "$dest\$command.exe"

Write-Host "Repository:  $url"
Write-Host "Command:     $command"
Write-Host "Tag:         $tag"
Write-Host "Target:      $target"
Write-Host "Archive:     $archive"
Write-Host "Destination: $dest"

$temp = New-TemporaryFile

try {
    Invoke-WebRequest -Uri $archive -OutFile $temp -UseBasicParsing -ErrorAction Stop | Out-Null
}
catch {
    Write-Error "Download failed. Please check your internet connection and try again."
    exit 1
}

Move-Item $temp "$temp.zip"
Expand-Archive "$temp.zip" -DestinationPath $temp


if (Test-Path $outfile) {
    $retry = $true
    while ($retry) {
        try {
            Remove-Item -Force $outfile -ErrorAction Stop
            $retry = $false
        }
        catch {
            # Match by name: the path of an elevated process is hidden from a normal shell
            if (Get-Process -Name $command -ErrorAction SilentlyContinue) {
                Write-Warning "$command.exe is currently running. Please close it before continuing."
                Pause
            }
            else {
                Write-Error "Failed to remove old $command.exe. $_"
                exit 1
            }
        }
    }
}

Move-Item "$temp\$command.exe" $outfile

if (-not (Test-Path $linkDestination)) {
    New-Item -ItemType SymbolicLink -Path $linkDestination -target $outfile | Out-Null
}

Remove-Item -Force "$temp.zip"
Remove-Item -Force -Recurse "$temp"

Write-Host ""
Write-Host "Installation successful!"

if ($Host.UI.RawUI.KeyAvailable) {
    $ans = Read-Host -Prompt "Run window-switcher.exe? (y/n)"
    if ($ans -eq "y") {
        & $outfile
        Write-Host "Run window-switcher.exe successful!"
        exit
    }
}
Write-Host "Please double-click '$outfile' to run it."