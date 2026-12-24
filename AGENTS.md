# Guia para quem mexe no folha

Leitor de EPUB em Rust, GTK 4 e WebKitGTK 6. O alvo é o nível dos apps do Omarchy: rápido, bonito e sem sobra. O `README.md` diz o que o app faz; aqui está como trabalhar nele. Fale com o Pedro em português; o código e os comentários são em inglês.

## Onde fica cada coisa

| Área | Arquivos |
| --- | --- |
| Janela, teclas e troca de telas | `app.rs`, `main.rs`, `window.css` |
| Home e biblioteca | `home.rs`, `shelf.rs`, `card.rs`, `library.rs` |
| Leitura | `reader.rs` (GTK), `reader.js` (páginas, seleção, links), `page.css` (o texto) |
| Listas, buscas e folhas | `panel.rs`, `quotes.rs`, `form.rs`, `confirm.rs` |
| Tempo de leitura | `log.rs` (grava), `stats.rs` (interpreta), `time.rs`, `poster.rs`, `report.rs` |
| Desenho | `pen.rs`, `dither.rs`, `ruler.rs`, `theme.rs` |
| Dados | `epub.rs`, `state.rs`, `settings.rs`, `vault.rs` (Obsidian) |
| Fora do app | `article.rs` e `article.js` (web), `assistant.rs` (comando `claude`), `dictionary.rs` |
| Textos | `lang.rs`, `words.rs` |

## Frentes de trabalho

Várias pessoas ou agentes podem trabalhar juntos: cada um na própria worktree, com commits pequenos. Só o Pedro decide o que entra na `master`.

- **Interface e usabilidade:** `*.css`, `panel.rs`, `home.rs`, `shelf.rs`, `card.rs`, `quotes.rs`, `time.rs`, `poster.rs` e as teclas de `reader.rs`.
- **Segurança:** o que vem de fora é hostil. Comece por `epub.rs` (zip e XML), o esquema `folha://` e `reader.js` (o livro não pode rodar script nem alcançar a rede), `article.rs` (links e `curl`), `assistant.rs` (o que vai na linha de comando) e `vault.rs` (caminhos dentro do cofre).
- **Desempenho:** `library.rs` e `epub.rs` (abrir muitos livros), `reader.js` (`measure`, `findOffset` e `left_from` andam pelo capítulo inteiro), `shelf.rs` e `dither.rs` (capas).

`app.rs`, `reader.rs`, `reader.js` e `words.rs` são de todos: mude só o trecho necessário e não reformate o resto. Quem mexe em segurança ou desempenho não muda a aparência; se precisar, mostre antes e depois em imagem.

## Regras do desenho

- Uma tinta sobre um papel, as duas cores do tema. No lugar de cinza, pontilhado (`Pen`) ou opacidade no texto secundário.
- Na interface, `"Courier Prime", monospace`. No computador do Pedro o fontconfig troca isso pela JetBrains Mono, e ele escolheu assim: não tire o `monospace`. No livro, a fonte escolhida.
- O foco é um bloco invertido. A opção escolhida aparece `[assim]`.
- O que não tem volta pergunta antes, com `confirm.rs`: mostra o que se perde, o botão diz a ação e o foco começa no seguro. O que a mesma tecla desfaz, como o marcador, não pergunta.
- Os rodapés mostram só teclas que funcionam ali (`hint` põe a tecla em negrito). Toda tecla de leitura aparece em `?`.
- A régua é o livro em escala, e o pontilhado de sumário liga o nome ao número.
- Tudo funciona pelo teclado, em meia tela e em quarto de tela, em tema claro e escuro.
- Nada trava a interface: trabalho pesado vai em `gio::spawn_blocking`, como em `shelf::load_cover`.

## Regras do código

- A menor mudança que resolve. Sem dependência nova para poucas linhas.
- Comentário curto, só com o porquê. Limite conhecido: `shortcut: <limite>, <quando trocar>`.
- Todo texto visível passa por `tr` ou `t!` e ganha uma linha `[en, pt, es]` em `words.rs`. Um arquivo novo que use `tr` entra em `SOURCES`, em `lang.rs`. Os testes cobram os dois.
- Posição no livro é o deslocamento no texto do capítulo, nunca o número da página. Não mude como `units()` conta: marcadores e destaques salvos dependem disso.
- `state.json` e `reading.jsonl` são a leitura do Pedro. Um formato novo precisa abrir o antigo.
- O GTK não aceita mudar tamanho durante a alocação: use `connect_resized` com `glib::idle_add_local_once`.

## Conferir

```
cargo test
cargo clippy          # já existem 10 erros antigos; não acrescente
tools/telas.sh nome 1600x900 - k:Return s:2 k:f s:.5 p:notas
```

`tools/telas.sh` abre o app numa tela invisível, com uma cópia dos livros e do estado, aperta teclas, clica e fotografa em `target/telas/`. O app de verdade não é tocado. Rode sem argumentos para ver os passos; várias execuções podem ir juntas. Ele desenha por software, então não serve para medir fluidez.

`tools/perfil.py` cria um leitor inventado em `target/perfil`; com `FOLHA_PROFILE=target/perfil`, as fotos não mostram a leitura do Pedro. Use sempre que a imagem for sair do computador.

O `wtype -k` ignora maiúsculas: para `J`, use `t:J`.
