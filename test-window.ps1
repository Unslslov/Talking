Add-Type -AssemblyName System.Windows.Forms
$form=New-Object Windows.Forms.Form
$form.Text='Talking Test Only'
$button=New-Object Windows.Forms.Button
$button.Text='Verify'
$button.Add_Click({$form.Text='Success'})
$form.Controls.Add($button)
[void]$form.ShowDialog()
