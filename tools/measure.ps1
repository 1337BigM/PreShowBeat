# Mesure de la mémoire et du CPU de PreShowBeat (outil de développement, J5).
#
# Lance l'exécutable, attend son démarrage, relève par processus (preshowbeat.exe et tous
# ses processus WebView2) la mémoire privée, la plage de travail privée (colonne « Mémoire »
# du Gestionnaire des tâches) et le CPU moyen, éventuellement fenêtre réduite, puis ferme la
# fenêtre, chronomètre la fermeture et vérifie qu'aucun processus ne reste.
# N'affiche que le nom et le type des processus : jamais de ligne de commande ni de chemin.
#
# Usage : powershell -File tools/measure.ps1 [-Exe <chemin>] [-Warmup 20] [-Window 20] [-Minimize] [-Label "texte"]

param(
  [string]$Exe = 'target\release\preshowbeat.exe',
  [int]$Warmup = 20,
  [int]$Window = 20,
  [switch]$Minimize,
  [string]$Label = ''
)

$ErrorActionPreference = 'Stop'

if (Get-Process preshowbeat -ErrorAction SilentlyContinue) {
  Write-Output 'PreShowBeat est déjà lancé : fermez-le avant la mesure (instance unique).'
  exit 1
}
if (-not (Test-Path $Exe)) {
  Write-Output "Exécutable introuvable : $(Split-Path -Leaf $Exe)"
  exit 1
}

# Les options de WebView2 viennent de la configuration de l'app, jamais de l'environnement.
Remove-Item Env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS -ErrorAction SilentlyContinue

Add-Type -Name Win -Namespace Psb -MemberDefinition '[DllImport("user32.dll")] public static extern bool ShowWindow(System.IntPtr h, int c);'

$root = Start-Process -FilePath $Exe -PassThru

function Get-TreeIds {
  $all = Get-CimInstance Win32_Process
  $born = @{}
  foreach ($q in $all) { $born[[int]$q.ProcessId] = $q.CreationDate }
  $ids = New-Object System.Collections.Generic.List[int]
  $ids.Add([int]$root.Id)
  $changed = $true
  while ($changed) {
    $changed = $false
    foreach ($q in $all) {
      $parent = [int]$q.ParentProcessId
      # Windows réutilise les numéros de processus : un vrai enfant est né après son parent.
      if ($ids.Contains($parent) -and -not $ids.Contains([int]$q.ProcessId) -and $q.CreationDate -ge $born[$parent]) {
        $ids.Add([int]$q.ProcessId); $changed = $true
      }
    }
  }
  return @{ Ids = $ids; All = $all }
}

function Get-Snapshot {
  $t = Get-TreeIds
  $perf = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process
  $snap = @{}
  foreach ($id in $t.Ids) {
    $p = Get-Process -Id $id -ErrorAction SilentlyContinue
    if (-not $p) { continue }
    $cmd = ($t.All | Where-Object { $_.ProcessId -eq $id }).CommandLine
    $type = if ($p.ProcessName -eq 'preshowbeat') { 'app' } else { 'principal' }
    if ($cmd -match '--type=([a-z\-]+)') { $type = $Matches[1] }
    if ($cmd -match '--utility-sub-type=[a-z]+\.mojom\.([A-Za-z]+)') { $type = $Matches[1] }
    $snap[$id] = [pscustomobject]@{
      Name = $p.ProcessName
      Type = $type
      Cpu = $p.TotalProcessorTime.TotalSeconds
      PrivateMB = $p.PrivateMemorySize64 / 1MB
      ManagerMB = (($perf | Where-Object { $_.IDProcess -eq $id }).WorkingSetPrivate) / 1MB
    }
  }
  return $snap
}

function Measure-Cpu([string]$title) {
  $a = Get-Snapshot; $t0 = Get-Date
  Start-Sleep -Seconds $Window
  $b = Get-Snapshot; $dt = ((Get-Date) - $t0).TotalSeconds
  $rows = foreach ($id in $b.Keys) {
    $cpu = if ($a.ContainsKey($id)) { 100 * ($b[$id].Cpu - $a[$id].Cpu) / $dt } else { 0 }
    [pscustomobject]@{
      Processus = $b[$id].Name
      Type = $b[$id].Type
      'Privée (Mo)' = [math]::Round($b[$id].PrivateMB, 1)
      'Gestionnaire (Mo)' = [math]::Round($b[$id].ManagerMB, 1)
      'CPU (%)' = [math]::Round($cpu, 1)
    }
  }
  Write-Output "--- $title"
  $rows | Sort-Object 'Privée (Mo)' -Descending | Format-Table -AutoSize | Out-String -Width 120 | Write-Output
  $priv = ($rows | Measure-Object 'Privée (Mo)' -Sum).Sum
  $man = ($rows | Measure-Object 'Gestionnaire (Mo)' -Sum).Sum
  $cpu = ($rows | Measure-Object 'CPU (%)' -Sum).Sum
  $app = ($rows | Where-Object { $_.Type -eq 'app' } | Measure-Object 'CPU (%)' -Sum).Sum
  Write-Output ('TOTAL : privée {0:N0} Mo · Gestionnaire {1:N0} Mo · CPU {2:N1} % d''un cœur (dont app Rust {3:N1} %) · {4} processus' -f $priv, $man, $cpu, $app, $rows.Count)
}

if ($Label) { Write-Output "=== $Label" }
Start-Sleep -Seconds $Warmup
Measure-Cpu 'fenêtre ouverte'

if ($Minimize) {
  $root.Refresh()
  $null = [Psb.Win]::ShowWindow($root.MainWindowHandle, 6)
  Start-Sleep -Seconds 3
  Measure-Cpu 'fenêtre réduite'
  $null = [Psb.Win]::ShowWindow($root.MainWindowHandle, 9)
  Start-Sleep -Seconds 2
}

$tree = (Get-TreeIds).Ids
$t0 = Get-Date
$null = $root.CloseMainWindow()
$forced = -not $root.WaitForExit(15000)
if ($forced) { Stop-Process -Id $root.Id -Force }
$closeS = ((Get-Date) - $t0).TotalSeconds
Start-Sleep -Seconds 3
$left = @($tree | Where-Object { Get-Process -Id $_ -ErrorAction SilentlyContinue }).Count
if ($forced) { Write-Output ('fermeture : plus de 15 s, arrêt forcé') } else { Write-Output ('fermeture : {0:N1} s' -f $closeS) }
Write-Output "processus résiduels : $left"
