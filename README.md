# TODIOX Engine 0.8 (experimental)

Engine de renderizacao propria em Rust. Projeto independente de `meu_navegador`.

## Rodar no Windows

```powershell
git pull origin main
cargo test
cargo run --release -- examples/welcome.html
```

Primeiro teste de acesso HTTPS a uma pagina real:

```powershell
cargo run --release -- https://www.google.com
```

O Google pode exibir apenas texto ou elementos parciais: **nao ha JavaScript, formularios, CSS remoto ou suporte completo a HTML moderno**. O teste verifica principalmente download HTTPS, parsing inicial e desenho do HTML retornado. O Google pode bloquear ou variar o HTML servido a clientes experimentais.

## O que ja existe

- Parser HTML experimental, fontes TrueType, pintura raster independente.
- CSS inline, interno e externo para arquivos locais; seletores basicos.
- Box Model parcial e layout flex horizontal simplificado.
- PNG/JPEG locais; demonstracao PNG gerada automaticamente.
- Navegacao por links locais e HTTP(S), voltar/avancar e rolagem.
- HTTPS via biblioteca Rust `ureq` (transporte, **nao** motor de renderizacao).
- CSS remoto inicial: ate 3 folhas externas, 512 KiB cada, com timeout.
- Entidades HTML nomeadas e numericas via `html-escape`.
- Limite de 2 MiB por documento HTML e timeouts de rede.
- Scripts ignorados na renderizacao; **nenhum JavaScript e executado**.
- Janela `minifb` para mostrar o framebuffer e capturar entrada.

## Limites e proximos passos

A renderizacao atual recria o framebuffer a cada quadro e ainda pode decodificar imagens repetidamente; isso precisa de cache, layout persistente e renderizacao apenas de areas alteradas. Nao ha garantia de baixo uso de RAM sem benchmarks no Windows. CSS remoto complexo, formularios de pesquisa, cookies, codificacao de texto, acessibilidade, DOM dinamico e JavaScript estao pendentes. Nao use a engine para autenticar em contas nem inserir dados sensiveis.

Para uma pagina de verdade, apenas receber HTML por HTTPS **nao equivale** a renderiza-la corretamente. A compatibilidade sera incremental.

## Barra de enderecos e pesquisa (experimental)

Pressione **F6** ou clique na barra superior para editar. Digite uma URL ou termos de busca e pressione **Enter**. Texto com espacos vira uma pesquisa do Google. A navegacao e limitada ao HTML recebido; nao ha formularios HTML nem JavaScript. A entrada de teclado atual e basica (ASCII) e ainda nao possui suporte a IME ou colagem. **Esc** cancela a edicao.

O consumo de RAM ainda nao foi medido nem otimizado sistematicamente. O framebuffer usa 4 bytes por pixel e a renderizacao atual e feita a cada iteracao; proximos passos: cache de fontes e imagens, renderizacao sob demanda, CSS seguro e parser HTML mais robusto.
