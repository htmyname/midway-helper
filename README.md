# Midway Helper

Ayudante de recetas para **Midway of Madness** (la Calle de la Locura), el evento Dark
Carnival de Dota 2. El evento no tiene la tienda clásica, así que las antigüedades nunca
muestran cómo se arman. Esta app sí: es una ventana aparte, dibujada como la tienda de Dota,
con la receta completa de cada objeto.

![Midway Helper: panel de receta a la izquierda, tienda a la derecha](docs/screenshot.png)

Hecha en Rust (egui), sin Electron: un solo `.exe` de pocos MB que casi no usa memoria.

## Qué hace

- **Tienda como la de Dota:** buscador, las pestañas Básicos y Mejoras con las categorías
  de Dota (solo los objetos que existen en el modo) y una pestaña **Evento** en lugar de
  Neutrales, con las 27 antigüedades, las que son parte de otras y los objetos de héroe del
  evento. Abajo, el árbol de receta del objeto elegido, como en el juego.
- **Panel de receta** al lado de la tienda, con el estilo del tooltip de Dota: la receta
  desplegada hasta los objetos básicos, cada forma de armarlo y en qué se usa.
- **Español e inglés**, con los nombres oficiales de Dota en cada idioma.
- Usa la fuente de Dota (Radiance), leída de tu instalación; no viene con la app.
- Muestra tu tecla de tienda de Dota, leída de tu configuración de teclas.

## Controles

| Botón | Qué hace |
|---|---|
| « / » (a la izquierda del buscador) | Oculta o muestra el panel de receta; la ventana se achica a solo la tienda |
| Cuadrícula / columnas | Cambia entre las dos vistas de la tienda de Dota |
| Engranaje | Idioma, lado de la tienda (derecha por defecto) y mostrar los objetos que aún no salen |
| Clic en un objeto | Muestra su receta |
| Botón "atrás" del ratón | Vuelve al objeto anterior |
| Ctrl+F / Esc | Ir al buscador / borrar la búsqueda |

Los ajustes se guardan en `%APPDATA%\midway-helper\settings.json`.

**Objetos que aún no salen:** cuatro objetos de Techies (Botas de Demolición, Bomba de
racimo, Muelle Explosivo y Trampa Estática) están en los archivos del evento pero sin imagen
en ningún lado del juego, así que parecen no haber salido todavía. Vienen ocultos; el
engranaje permite mostrarlos.

## ¿Es seguro usarla con Dota abierto?

Sí. La app es una ventana aparte que solo **lee archivos** del disco: los datos del
evento (ya incluidos en la app), la fuente de Dota y tu archivo de teclas. No lee la memoria
del juego, no inyecta nada en él, no toca la red ni modifica ningún archivo de Dota.

## Planeado

- Modo overlay: aparece solo mientras mantienes apretada la tecla de la tienda.
- Recetas de los objetos que tienes en la partida (Game State Integration de Dota).
- Filtrar por el héroe que estás jugando.

## Compilar

Necesitas [Rust](https://rustup.rs). Con el toolchain por defecto de Windows (MSVC, que pide
Visual Studio Build Tools) no hace falta nada más:

```bash
cargo build --release        # target/release/midway-helper.exe, un solo archivo
cargo run --release -- --select item_dc_trident   # abre mostrando un objeto
cargo test --release
```

Con el toolchain `x86_64-pc-windows-gnu` hace falta un MinGW-w64 completo (por ejemplo
WinLibs): copia `.cargo/config.example.toml` a `.cargo/config.toml` y pon tus rutas.

## Datos del juego

Los objetos, recetas, nombres e iconos de `data/` se generan desde los archivos de Dota 2
con `tools/extract_data.py`. Después de un parche de Dota se vuelve a correr para
actualizarlos (por ejemplo, cuando salgan las imágenes de los objetos de Techies). Los pasos
están en [tools/README.md](tools/README.md).

## Licencia

El código está bajo la licencia GNU GPL v3.0 o posterior, ver [LICENSE](LICENSE).

Dota 2, Midway of Madness, los nombres de los objetos y sus imágenes son propiedad de Valve
Corporation y no están cubiertos por esa licencia. Este es un proyecto de fans, sin relación
con Valve ni respaldado por ella.
