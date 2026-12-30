param(
    [string]$LlamaCppTag = "b13638",
    [int]$Jobs = 6
)

$ErrorActionPreference = "Stop"

$repoRoot  = Split-Path -Parent $PSScriptRoot
$bridgeH   = Join-Path $repoRoot "crates\openloka-runtime\cpp\ggml_ioring_moe_bridge.h"
$bridgeWin = Join-Path $repoRoot "crates\openloka-runtime\cpp\ggml_ioring_moe_win32.hpp"
$bridgeCc  = Join-Path $repoRoot "crates\openloka-runtime\cpp\ggml_ioring_moe_bridge.cpp"

$workRoot = Join-Path $env:TEMP "openloka_llamacpp_ioring"
$srcDir   = Join-Path $workRoot "llama.cpp"
$buildDir = Join-Path $workRoot "build_msvc_ioring"

if (-not (Test-Path (Join-Path $srcDir ".git"))) {
    New-Item -ItemType Directory -Path $srcDir -Force | Out-Null
    git init $srcDir
    git -C $srcDir remote add origin https://github.com/ggml-org/llama.cpp.git
    git -C $srcDir fetch --depth 1 origin tag $LlamaCppTag
}
git -C $srcDir checkout -f $LlamaCppTag

Copy-Item $bridgeH   (Join-Path $srcDir "ggml\include\ggml_ioring_moe_bridge.h") -Force
Copy-Item $bridgeWin (Join-Path $srcDir "ggml\src\ggml_ioring_moe_win32.hpp") -Force
Copy-Item $bridgeCc  (Join-Path $srcDir "ggml\src\ggml_ioring_moe_bridge.cpp") -Force

# 1. Patch ggml/src/CMakeLists.txt to compile ggml_ioring_moe_bridge.cpp into ggml-base.dll
$ggmlCmake = Join-Path $srcDir "ggml\src\CMakeLists.txt"
$cText = Get-Content $ggmlCmake -Raw
$cText = $cText.Replace("            gguf.cpp)", "            gguf.cpp`n            ggml_ioring_moe_bridge.cpp)")
Set-Content -Path $ggmlCmake -Value $cText -NoNewline

# 1b. Guard GCC-only -fno-lto flag & enable MSVC hardware __FMA__/__F16C__/__SSSE3__/__SSE4_2__ in ggml-cpu
$cpuCmake = Join-Path $srcDir "ggml\src\ggml-cpu\CMakeLists.txt"
$cpuCmakeText = Get-Content $cpuCmake -Raw
$cpuCmakeText = $cpuCmakeText.Replace(
    'target_compile_options(${GGML_CPU_FEATS_NAME} PRIVATE -fno-lto)',
    "if (NOT MSVC)`n        target_compile_options(`${GGML_CPU_FEATS_NAME} PRIVATE -fno-lto)`n    endif()"
)
$cpuCmakeText = $cpuCmakeText.Replace(
    'list(APPEND ARCH_DEFINITIONS GGML_AVX2 GGML_FMA GGML_F16C)',
    'list(APPEND ARCH_DEFINITIONS GGML_AVX2 GGML_FMA GGML_F16C __FMA__ __F16C__ __SSSE3__ __SSE4_2__)'
)
Set-Content -Path $cpuCmake -Value $cpuCmakeText -NoNewline

# 2. Patch src/llama-mmap.cpp
$mmapCpp = Join-Path $srcDir "src\llama-mmap.cpp"
$mText = Get-Content $mmapCpp -Raw
$mText = $mText.Replace('#include "ggml.h"', "#include `"ggml.h`"`n#include `"ggml_ioring_moe_bridge.h`"")
$mText = $mText.Replace(
    'if (prefetch > 0) {',
    "ggml_ioring_moe_register_mapping(addr, size, (void *) hFile);`n        if (prefetch > 0 && !ggml_ioring_moe_is_enabled()) {"
)
$mText = $mText.Replace(
    'if (hMapping) {',
    "ggml_ioring_moe_unregister_mapping(addr);`n        if (hMapping) {"
)
$mText = $mText.Replace(
    'if (mr.empty()) {',
    'if (mr.empty() || ggml_ioring_moe_is_enabled()) {'
)
Set-Content -Path $mmapCpp -Value $mText -NoNewline

# 3. Patch ggml/src/ggml-cpu/ggml-cpu.c using CRLF/LF-safe regex (layer-fused QD=24 staging)
$cpuC = Join-Path $srcDir "ggml\src\ggml-cpu\ggml-cpu.c"
$gText = Get-Content $cpuC -Raw
$gText = "#include `"ggml_ioring_moe_bridge.h`"`n" + $gText
$pattern = '(matrix_row_counts\[i02\] \+= 1;\r?\n\s*\}\r?\n\s*\}\r?\n)(\s*\})'
if ($gText -notmatch $pattern) { throw "Failed matching stage site in ggml-cpu.c" }
$stageCall = '        ggml_ioring_moe_stage_layer_experts(params->threadpool ? params->threadpool->cgraph : NULL, dst, src0->data, nb02, n_as, matrix_row_counts);'
$gText = [regex]::Replace($gText, $pattern, '${1}' + $stageCall + "`n" + '${2}', 1)

if (-not $gText.Contains('const char * src0_cur = (const char *) src0->data + cur_a * nb02;')) {
    throw "Failed matching src0_cur in ggml-cpu.c"
}
$gText = $gText.Replace(
    'const char * src0_cur = (const char *) src0->data + cur_a * nb02;',
    "const char * ioring_ptr = ggml_ioring_moe_get_staged_ptr(src0->data, cur_a);`n        const char * src0_cur = ioring_ptr ? ioring_ptr : ((const char *) src0->data + cur_a * nb02);"
)
Set-Content -Path $cpuC -Value $gText -NoNewline

# 4. Patch ggml/src/ggml-cpu/tiled/tiled.cpp
$tiledCpp = Join-Path $srcDir "ggml\src\ggml-cpu\tiled\tiled.cpp"
$tText = Get-Content $tiledCpp -Raw
$tText = "#include `"ggml_ioring_moe_bridge.h`"`n" + $tText
if (-not $tText.Contains('const char * src0_cur = (const char *) src0->data + cur_a * nb02;')) {
    throw "Failed matching src0_cur in tiled.cpp"
}
$tText = $tText.Replace(
    'const char * src0_cur = (const char *) src0->data + cur_a * nb02;',
    "const char * ioring_ptr = ggml_ioring_moe_get_staged_ptr(src0->data, (int) cur_a);`n    const char * src0_cur = ioring_ptr ? ioring_ptr : ((const char *) src0->data + cur_a * nb02);"
)
Set-Content -Path $tiledCpp -Value $tText -NoNewline

# 5. Configure & build with VS 2022 BuildTools (cl.exe + Ninja, -j $Jobs)
$vsDevCmd = "C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools\Common7\Tools\VsDevCmd.bat"
if (-not (Test-Path $vsDevCmd)) { throw "VsDevCmd.bat not found at $vsDevCmd" }

$cmdLine = "`"$vsDevCmd`" -arch=x64 -host_arch=x64 && cmake -S `"$srcDir`" -B `"$buildDir`" -G Ninja -DCMAKE_BUILD_TYPE=Release -DBUILD_SHARED_LIBS=ON -DGGML_NATIVE=OFF -DGGML_BACKEND_DL=ON -DGGML_CPU_ALL_VARIANTS=OFF -DGGML_SSE42=ON -DGGML_AVX=ON -DGGML_AVX2=ON -DGGML_FMA=ON -DGGML_F16C=ON -DGGML_AVX_VNNI=ON -DGGML_BMI2=ON -DGGML_OPENMP=OFF -DLLAMA_OPENSSL=OFF -DLLAMA_BUILD_TESTS=OFF -DLLAMA_BUILD_EXAMPLES=OFF -DLLAMA_BUILD_TOOLS=ON -DLLAMA_BUILD_SERVER=ON -DLLAMA_BUILD_UI=OFF && cmake --build `"$buildDir`" --target llama-server -j $Jobs"

cmd.exe /c $cmdLine
if ($LASTEXITCODE -ne 0) { throw "CMake/Ninja build failed with exit code $LASTEXITCODE" }

# 6. Stage specialized engine directory alongside official Vulkan backend plugin DLL
$enginesRoot = Join-Path $env:LOCALAPPDATA "OpenLoka\engines"
$baselineDir = Join-Path $enginesRoot "llama.cpp_b13638_vulkan"
$destDir     = Join-Path $enginesRoot "llama.cpp_b13638_ioring_vulkan"
New-Item -ItemType Directory -Path $destDir -Force | Out-Null

Get-ChildItem (Join-Path $buildDir "bin") -File | Where-Object { $_.Extension -in @(".exe", ".dll") } | ForEach-Object {
    Copy-Item $_.FullName -Destination (Join-Path $destDir $_.Name) -Force
}
Copy-Item (Join-Path $destDir "llama-server.exe") (Join-Path $destDir "llama-server-ioring.exe") -Force

if (Test-Path (Join-Path $baselineDir "ggml-vulkan.dll")) {
    Copy-Item (Join-Path $baselineDir "ggml-vulkan.dll") (Join-Path $destDir "ggml-vulkan.dll") -Force
}

Write-Output "=== Smoke Probing llama-server-ioring.exe ==="
& (Join-Path $destDir "llama-server-ioring.exe") --version
& (Join-Path $destDir "llama-server-ioring.exe") --list-devices
