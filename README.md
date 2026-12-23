# folha

Leitor de EPUB para Linux: simples, em um tom só, com as cores do tema do Omarchy.

- **Instalar:** `./install.sh` (precisa de Rust, GTK 4.18+ e WebKitGTK 6)
- **Livros:** coloque os `.epub` em `~/Books`. Cada subpasta vira uma estante.
- **Artigos:** na tela inicial, `n` guarda o artigo de um link na estante `Artigos` (precisa do `curl`).
- **Teclas:** `?` durante a leitura mostra todas.
- **Destaques:** `v` escolhe um trecho, `enter` destaca, `n` destaca com nota. Em `d`, `y` copia os do livro em Markdown.

Posições, marcadores, destaques e ajustes ficam em `~/.local/state/folha/state.json`. É o arquivo para copiar no backup.

O tempo em cada página fica em `reading.jsonl`, na mesma pasta. Nada disso sai do computador.

A extração dos artigos usa o [Readability](https://github.com/mozilla/readability), da Mozilla (Apache 2.0).
