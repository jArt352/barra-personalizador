# Compila la Barra y la instala para el usuario actual (sin permisos de administrador).
# Para quitarla: .\instalar.ps1 -Quitar
param([switch]$Quitar)
$ErrorActionPreference = 'Stop'
$destino = Join-Path $env:LOCALAPPDATA 'Programs\Personalizador\Personalizador-Dock.exe'
if ($Quitar) {
    if (Test-Path $destino) {
        Start-Process $destino '--usar-windows' -Wait
        Start-Process $destino '--quitar-registro' -Wait
        Remove-Item $destino
    }
    return
}
cargo build --release --manifest-path "$PSScriptRoot\Cargo.toml"
if ($LASTEXITCODE) { throw 'No se pudo compilar' }
$salida = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }
New-Item -ItemType Directory -Force (Split-Path $destino) | Out-Null
if (Test-Path $destino) { Start-Process $destino '--cerrar' -Wait }
Copy-Item "$salida\release\personalizador-dock.exe" $destino -Force
Start-Process $destino '--registrar' -Wait
Start-Process $destino
