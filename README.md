# folha

Leitor de EPUB para Linux: simples, em um tom só, com as cores do tema do Omarchy.

- **Idioma:** começa em inglês; português e espanhol ficam nos ajustes (`a`). Os textos estão em `src/words.rs`.
- **Instalar:** `./install.sh` (precisa de Rust, GTK 4.18+ e WebKitGTK 6)
- **Livros:** coloque os `.epub` em `~/Books`. Cada subpasta vira uma estante.
- **Artigos:** na tela inicial, `n` guarda o artigo de um link na estante `Artigos` (precisa do `curl`).
- **Tela inicial:** a estante. A grossura do livro é o tamanho dele e a fita desce até onde você leu; em contorno, o que está na trilha e ainda falta. Embaixo, as gavetas: `/` biblioteca, `d` destaques, `s` tempo, `n` artigo e `a` ajustes.
- **Biblioteca:** `/` lista tudo por estante e filtra enquanto você digita; numa janela larga, a ficha ao lado mostra a capa, a régua dos capítulos, o tempo e os destaques do livro.
- **Sumário:** `t` durante a leitura mostra cada capítulo com um quadrado por página; `l` abre as seções.
- **Andar no livro:** `J` e `K` mudam de capítulo, `0` a `9` vão a um décimo do livro e `backspace` desfaz o salto. Um clique na margem vira a página.
- **Notas:** clicar no número de uma nota a abre embaixo, sem sair da página; `f` lista as notas e os links da página.
- **Ajustes:** `a` muda a letra e as margens com uma amostra da página à vista. Em janela larga, dá para ler em duas páginas lado a lado.
- **Teclas:** `?` durante a leitura mostra todas.
- **Resumo:** no fim de um capítulo lido, três frases suas (ideia, trade-off e onde já viu isso). `r` abre a qualquer hora.
- **Obsidian:** resumos e destaques vão para a nota do livro em `Leituras/` do cofre aberto por último; artigos, para "Lidos" em `Trilha.md`. O que já estava escrito não muda.
- **Tempo:** `s` mostra quando você leu, o ritmo e em quais livros; ali, `r` abre a retrospectiva do mês ou do ano, e `g` guarda a imagem.
- **Dicionário:** `w`, ou dois cliques numa palavra. Inglês–português, sem internet.
- **Claude:** depois de `v`, `e` explica, `t` traduz e `c` dá um exemplo. Usa o comando `claude`, com a sua conta.
- **Destaques:** `v` escolhe um trecho, `enter` destaca, `n` destaca com nota. Em `d`, cada trecho aparece com a nota na margem e o lugar dele no livro; `y` copia os do livro em Markdown.

Posições, marcadores, destaques e ajustes ficam em `~/.local/state/folha/state.json`. É o arquivo para copiar no backup.

O tempo em cada página fica em `reading.jsonl`, na mesma pasta. Nada disso sai do computador. Só o trecho que você manda ao Claude sai, com um pouco do texto em volta e o título do livro.

A extração dos artigos usa o [Readability](https://github.com/mozilla/readability), da Mozilla (Apache 2.0). O dicionário junta o FreeDict e o Wikcionário; veja `data/dicionario/LEIAME.md`.

Para mexer no código, veja `AGENTS.md`.
