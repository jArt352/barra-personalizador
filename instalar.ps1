# Compila la Barra y la instala para el usuario actual (sin permisos de administrador).
# Para quitarla: Configuracion > Aplicaciones instaladas.
$ErrorActionPreference = 'Stop'
cargo build --release --locked --manifest-path "$PSScriptRoot\Cargo.toml"
if ($LASTEXITCODE) { throw 'No se pudo compilar' }
$salida = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { "$PSScriptRoot\target" }
$p = Start-Process "$salida\release\personalizador-dock.exe" '--instalar' -PassThru
$null = $p.Handle # sin esto, ExitCode sale vacio
$p.WaitForExit() # -Wait esperaria tambien a la barra que se abre
if ($p.ExitCode) { throw 'No se pudo instalar' }
