# TODIOX Engine 0.2

Engine experimental independente, escrita em Rust. **Nao altera o repositorio meu_navegador.**

## Executar no Windows

```powershell
cargo run --release -- examples/welcome.html
```

Abre uma janela nativa maximizada. **F11** alterna tela cheia sem bordas; **Esc** fecha; roda do mouse, setas, Page Up/Down, Home/End fazem rolagem. Redimensionar a janela recalcula a largura do texto.

## Implementado

- Parser HTML recursivo proprio (subset experimental)
- Layout vertical e quebra de linha propria
- Renderizacao raster de texto e retangulos em buffer RGB proprio
- Algumas tags HTML e estilos CSS inline (color, font-size, font-weight, margin-top, margin-bottom, background-color, display:none)
- Janela nativa usando minifb **somente para exibir pixels e ler teclado/mouse**

## Limitacoes importantes

Nao e uma engine compativel com padroes web modernos. Nao possui HTTPS, rede, imagens, JavaScript, Flexbox, Grid, seletores CSS ou fontes proporcionais. A fonte bitmap basica nao cobre bem caracteres acentuados. Elementos inline ainda nao compartilham a mesma linha. O modo tela cheia usa uma janela sem bordas nas dimensoes do monitor principal.

O objetivo e evoluir gradualmente o parser, CSS, layout, renderizacao e interacao, mantendo a engine independente de WebView2/Chromium/Servo.
