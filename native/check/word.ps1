# Optional test. Use a separate blank Word instance without saving any files.
param([Parameter(Mandatory=$true)][string]$TestBinary, [switch]$SharedClick)
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Windows.Forms
if (Get-Process WINWORD -ErrorAction SilentlyContinue) {throw 'Close Word before this isolated test.'}
$word=New-Object -ComObject Word.Application
$doc=$null
$cover=$null
try {
    if ($word.Documents.Count -ne 0) {throw 'Expected empty Word instance.'}
    $doc=$word.Documents.Add()
    $word.Visible=$true
    $doc.ActiveWindow.Caption="TalkingWordProbe"
    $doc.Content.Text="AAAA BBBB"
    $word.Selection.SetRange(0,0)
    Start-Sleep -Milliseconds 900
    $h=$doc.ActiveWindow.Hwnd
    $process=Get-Process WINWORD | Where-Object {$_.MainWindowHandle -eq $h}
    if (!$process) {throw 'Test window unavailable'}
    $x=0;$y=0;$w=0;$height=0
    $doc.ActiveWindow.GetPoint([ref]$x,[ref]$y,[ref]$w,[ref]$height,$doc.Range(5,6))
    $env:TALKING_WORD_HWND="$h"
    $env:TALKING_WORD_PID="$($process.Id)"
    $env:TALKING_WORD_X="$($x+1)"
    $env:TALKING_WORD_Y="$($y+[int]($height/2))"
    if ($SharedClick) {
        $word.Activate()
        Start-Sleep -Milliseconds 500
        if ($word.Selection.Start -ne 0) {throw 'Unexpected initial selection'}
        & $TestBinary pc::tests::word_shared_click --exact --ignored --nocapture | Out-Host
        if ($LASTEXITCODE) {throw 'Shared mouse test failed'}
        Write-Output "Word caret after shared click: $($word.Selection.Start)"
        if ($word.Selection.Start -ne 5 -or $word.Selection.End -ne 5) {throw 'Click missed its target'}
        return
    }
    $cover=New-Object Windows.Forms.Form
    $cover.Text="Talking mouse test"
    $cover.Show()
    $cover.Activate()
    [Windows.Forms.Application]::DoEvents()
    Write-Output $process.MainWindowTitle
    & $TestBinary hand::tests::word_document --exact --ignored --nocapture | Out-Host
    if($LASTEXITCODE){throw 'Input test failed'}
    $observed=$doc.Content.Text.Trim()
    Write-Output "Expected 'AAAA TESTBBBB', observed '$observed'"
    if ($observed -ne 'AAAA TESTBBBB') {throw 'Background edit missed its target.'}
} finally {
    if($cover){$cover.Dispose()}
    if($doc){$doc.Close(0)}
    if($word.Documents.Count -eq 0){$save=0;$word.Quit([ref]$save)}
}
