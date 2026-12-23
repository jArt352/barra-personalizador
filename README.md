# Barra Personalizador

Una barra de tareas flotante, de vidrio y adaptable para Windows. La original no se borra: se vuelve a ella con un clic.

- Apps ancladas y abiertas, que se reordenan arrastrándolas.
- Se coloca en cualquier borde de la pantalla y se le cambia el tamaño.
- Toma los colores de la ventana que tengas abierta.
- Idioma, wifi, volumen, batería, reloj y calendario.
- Si falla varias veces seguidas, devuelve la barra de Windows.

## Instalar

Necesita [Rust](https://rustup.rs) y Windows 10 u 11. Probada en Windows 11 con una pantalla.

```powershell
powershell -ExecutionPolicy Bypass -File .\instalar.ps1
```

Para elegir barra, posición y tamaño: menú Inicio → **Configuración de la barra de tareas**.
Para quitarla: `powershell -ExecutionPolicy Bypass -File .\instalar.ps1 -Quitar`.

## Con otros programas

Funciona sola. Si además están instalados, aprovecha:

- **[Personalizador](https://github.com/jArt352/personalizador)**: usa los iconos que hayas puesto con él.
- **[VorzLetras](https://github.com/jArt352/vorzletras)**: añade un botón ♪ para mostrar y esconder el reproductor.

## Licencia

MIT
