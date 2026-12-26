# Run in PowerShell 7 on Windows. No input from the user's current map is used.
param([string]$Exe = "$PSScriptRoot\..\release\ProjectMap.exe")
$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Drawing
if (-not ('MapBench' -as [type])) {
    Add-Type @"
using System;
using System.Runtime.InteropServices;
public class MapBench {
    [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr h, IntPtr dc, uint fl);
    [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h, out System.Drawing.Rectangle r);
    [DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr h, IntPtr p, string cls, IntPtr name);
    [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int p);
    [DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr h,int m,IntPtr w,int l);
    [DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr h,int m,int w,int l);
    [DllImport("user32.dll")] public static extern int GetDpiForWindow(IntPtr h);
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h,IntPtr after,int x,int y,int w,int ht,int fl);
    [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
}
"@ -ReferencedAssemblies System.Drawing.Primitives
}
function New-MeasurementGraph([int]$columns,[int]$rows){
    $count=$columns*$rows
    $nodes=foreach($i in 0..($count-1)){
        @{
            id=$i+1; x=($i%$columns)*352; y=[Math]::Floor($i/$columns)*196 -as [int]
            title="开发模块 $i"; description="测试依赖图的拖动与保存"
            status='Planned'; experiment=$false; archived=$false
            tasks=@(@{text='验证结果';done=$false}); files=@('src/main.rs')
        }
    }
    $links=foreach($i in 1..($count-1)){if($i%$columns){,@($i,($i+1))}}
    @{version=1;name="测试 $count";nodes=$nodes;links=$links;next_id=$count+1}
}
function Get-BenchmarkWindow($app){
    for($i=0;$i -lt 60;$i++){
        Start-Sleep -Milliseconds 100
        $handle=[intptr]::Zero
        do {
            $handle=[MapBench]::FindWindowEx(0,$handle,'ProjectMap.Native',0)
            if ($handle -eq [intptr]::Zero){break}
            $owner=0
            $null=[MapBench]::GetWindowThreadProcessId($handle,[ref]$owner)
            if($owner -eq $app.Id){return $handle}
        }while($true)
    }
    throw 'Project Map did not start'
}
function Invoke-MapMeasurement($graph){
    $file=Join-Path $env:PROJECT_MAP_HOME '示例项目.pmap'
    $graph | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath $file -Encoding utf8
    $app=Start-Process -FilePath $Exe -WindowStyle Hidden -PassThru
    try{
        $win=Get-BenchmarkWindow $app
        $scale=[MapBench]::GetDpiForWindow($win)/96
        $null=[MapBench]::SetWindowPos($win,0,-6000,0,[int](1500*$scale),[int](938*$scale),84)
        Start-Sleep -Milliseconds 400
        $rect=New-Object System.Drawing.Rectangle
        $null=[MapBench]::GetClientRect($win,[ref]$rect)
        $bmp=New-Object System.Drawing.Bitmap($rect.Width,$rect.Height)
        $gfx=[System.Drawing.Graphics]::FromImage($bmp)
        $dc=$gfx.GetHdc()
        $null=[MapBench]::PrintWindow($win,$dc,3)
        $app.Refresh()
        $initial=$app.WorkingSet64
        # Start a pan from the blank top left. Include synchronous frame capture in timing.
        $pos=[int](28*$scale)+65536*[int](131*$scale)
        $null=[MapBench]::SendMessageW($win,513,1,$pos)
        $times=foreach($i in 1..11) {
            $timer=[Diagnostics.Stopwatch]::StartNew()
            $null=[MapBench]::SendMessageW($win,512,1,($pos+$i))
            if(![MapBench]::PrintWindow($win,$dc,3)){throw 'Frame capture failed'}
            $timer.Elapsed.TotalMilliseconds
        }
        $null=[MapBench]::SendMessageW($win,514,0,($pos+11))
        $saves=foreach($i in 1..11){
            $x=if($i%2){149}else{218}
            $p=($rect.Width-[int]($x*$scale))+65536*[int](243*$scale)
            $timer=[Diagnostics.Stopwatch]::StartNew()
            $null=[MapBench]::SendMessageW($win,513,1,$p)
            $null=[MapBench]::SendMessageW($win,514,0,$p)
            $timer.Elapsed.TotalMilliseconds
            Start-Sleep -Milliseconds 70
        }
        $app.Refresh()
        $readback=Get-Content -LiteralPath $file -Raw | ConvertFrom-Json
        if($readback.nodes[0].status -ne 'Done' -or $readback.nodes.Count -ne $graph.nodes.Count){throw 'Save check failed'}
        [pscustomobject]@{
            Nodes=$graph.nodes.Count; Edges=$graph.links.Count
            Size="$($rect.Width)x$($rect.Height)"; InitialMiB=[math]::Round($initial/1MB,1)
            AfterMiB=[math]::Round($app.WorkingSet64/1MB,1)
            PanCaptureMs=[math]::Round(($times | Sort-Object)[5],2)
            SaveMs=[math]::Round(($saves | Sort-Object)[5],2)
        }
    } finally {
        if($dc){$gfx.ReleaseHdc($dc)}
        if($gfx){$gfx.Dispose()}
        if($bmp){$bmp.Dispose()}
        if($win -and !$app.HasExited){$null=[MapBench]::PostMessageW($win,16,0,0)}
        if(!$app.WaitForExit(3000)){$app.Kill()}
    }
}
$oldHome=$env:PROJECT_MAP_HOME
$context=[MapBench]::SetThreadDpiAwarenessContext(-4)
try{
    $env:PROJECT_MAP_HOME=(New-Item -ItemType Directory -Path "$PSScriptRoot\..\.cache\bench-$([guid]::NewGuid())" -Force).FullName
    Invoke-MapMeasurement (New-MeasurementGraph 10 10)
    Invoke-MapMeasurement (New-MeasurementGraph 25 20)
    Invoke-MapMeasurement (New-MeasurementGraph 40 25)
}finally{
    $env:PROJECT_MAP_HOME=$oldHome
    $null=[MapBench]::SetThreadDpiAwarenessContext($context)
}
