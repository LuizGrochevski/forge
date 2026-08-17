# forge

CLI de acompanhamento de treino. Registra peso, reps e séries de cada exercício, calcula sua carga máxima estimada (1RM) e sugere quando é hora de subir o peso.

Escrito em Rust, com banco local em SQLite. Quinto projeto da leva "fora do universo de segurança", fechando a trinca de projetos Rust junto com `mnemo` e `habitus` — mesma stack, domínio novo (progressão de treino em vez de memorização ou hábitos).

## Por que existe

Progressão de carga é o princípio central de qualquer treino de força: sem aumentar peso/reps ao longo do tempo, o corpo para de se adaptar. O `forge` automatiza a parte que costuma ser feita de cabeça ou em planilha solta — decidir "hoje eu aumento o peso ou repito?" — com uma regra simples e consistente, além de acompanhar a evolução estimada de carga máxima (1RM) sessão a sessão.

## Como funciona hoje (MVP)

- Cadastro de exercícios (`forge exercise <nome>`)
- Registro de sessão de treino (`forge log <exercise> <peso> <reps> <séries>`)
- Cálculo automático de 1RM estimado (fórmula de Epley) a cada registro
- Histórico completo por exercício (`forge history <exercise>`), com 1RM estimado em cada entrada
- Sugestão de progressão (`forge suggest <exercise> [--target N] [--scheme linear|double|undulating] [--min-reps N] [--max-reps N]`): três esquemas selecionáveis —
  - **linear**: sobe peso fixo (2.5kg) ao bater a meta de reps
  - **double** (dupla progressão): trabalha numa faixa de reps (ex: 8-12), só sobe peso ao bater o teto da faixa
  - **undulating** (ondulada): a cada 3 sessões, uma é "pesada" (sobe 5kg), as outras repetem o peso
- Melhor sessão histórica (`forge best <exercise> [--top N]`): mostra a(s) sessão(ões) com maior 1RM estimado, padrão top 1, configurável pra ver um ranking maior
- Remoção de exercício (`forge delete <exercise>`): apaga o exercício e todo o seu histórico de treinos, com confirmação interativa (s/N) antes de executar
- Validação de inputs no `log`: peso, reps e séries precisam ser maiores que zero, com mensagem de erro clara em vez de falha crua
- Exportação de histórico pra CSV (`forge export <exercise> [--output arquivo.csv]`), com data, peso, reps, séries e 1RM estimado
- Planos de treino A/B/C (`forge plan create|add|show|list`): agrupa exercícios com séries/reps alvo num plano nomeado
- Gráfico ASCII de evolução do 1RM (`forge chart <exercise>`): barras horizontais proporcionais ao 1RM de cada sessão, na ordem cronológica
- Deload automático: se você ficar 3+ sessões seguidas travado no mesmo peso, a sugestão escala automaticamente pra "deload" (reduz ~10%, arredondado pro 0.5kg mais próximo), em vez de insistir pra sempre
- Modo guiado (`forge plan run <plano>`): percorre os exercícios do plano um a um, mostra a meta e a sugestão de peso, e pergunta se você quer registrar o treino ali mesmo
- Integração com o `habitus`: todo `forge log` bem-sucedido (manual ou via `plan run`) marca automaticamente o hábito "treinar" como feito no dia, no banco do `habitus` — sem precisar rodar os dois programas
- Modo TUI (`forge tui`): visão geral navegável (setas ↑/↓) de todos os exercícios cadastrados, com melhor peso, 1RM estimado e contagem de sessões de cada um. Apertando Enter num exercício, mostra o gráfico ASCII de evolução do 1RM dele em tela cheia (Esc/Backspace volta pra lista, q sai)
- Testes unitários (dentro de `progression.rs`) e testes de integração (`tests/integration_test.rs`, rodando contra um banco SQLite em memória) cobrindo o fluxo completo: cadastro → múltiplos logs → sugestão → deload → planos
- Múltiplos perfis (`forge profile create|list|use|current`): cada perfil tem seus próprios exercícios, planos e histórico, totalmente isolados no mesmo banco — útil pra compartilhar o forge com outra pessoa (ex: cônjuge) sem misturar os treinos. Perfil ativo persiste entre execuções via arquivo local (`.forge_active_profile`)
- Caminho do banco do `habitus` configurável via variável de ambiente `FORGE_HABITUS_DB`, com fallback pro caminho relativo padrão (`../habitus/habitus.db`) se a variável não estiver definida

## Stack

- **Rust** (edition 2021)
- `rusqlite` (SQLite embutido, feature `bundled`)
- `clap` (parsing de CLI via derive macros)
- `chrono` (datas dos registros)
- `anyhow` (tratamento de erros simplificado)
- `csv` (exportação de histórico)
- `ratatui` + `crossterm` (interface TUI)

Estrutura do crate: `src/lib.rs` expõe os módulos (`db`, `models`, `progression`, `export`, `chart`, `tui`, `habitus_link`) como biblioteca, e `src/main.rs` é só a camada de CLI por cima dela — isso é o que permite os testes em `tests/integration_test.rs` existirem (testes de integração só enxergam a API pública de uma lib, não de um binário puro).

Ambiente de desenvolvimento: Termux/Android, sem Docker.

## Uso

```bash
cargo build --release

./target/release/forge exercise "supino"
./target/release/forge log "supino" 60 10 3
./target/release/forge suggest "supino"
./target/release/forge suggest "supino" --scheme double --min-reps 8 --max-reps 12
./target/release/forge suggest "supino" --scheme undulating
./target/release/forge history "supino"
./target/release/forge best "supino" --top 3
./target/release/forge chart "supino"
./target/release/forge export "supino" --output meu_treino.csv

./target/release/forge plan create "A"
./target/release/forge plan add "A" "supino" 3 10
./target/release/forge plan show "A"
./target/release/forge plan list

./target/release/forge delete "supino"
./target/release/forge tui

./target/release/forge profile create "esposa"
./target/release/forge profile use "esposa"
./target/release/forge profile list
./target/release/forge profile current

# variável de ambiente opcional, aponta o forge pro banco do habitus
export FORGE_HABITUS_DB="/caminho/completo/habitus.db"

# rodar os testes (unitários + integração)
cargo test
```

## Roadmap

### Concluído
- [x] Comando `forge best <exercise>` — mostra o maior 1RM já registrado, não só o da última sessão
- [x] Comando `forge delete <exercise>` — remover exercício e seu histórico
- [x] Validação de inputs inválidos (peso, reps ou séries ≤ 0, com mensagem clara)
- [x] Parâmetro configurável de meta de reps (`--target`, padrão 10)
- [x] Comando `forge best` listar top N sessões (`--top`), não só a melhor
- [x] Confirmação interativa antes de `forge delete` (s/N)
- [x] Suporte a múltiplos esquemas de progressão (linear, dupla progressão, ondulada) via `--scheme`
- [x] Exportação de histórico pra CSV (`forge export`)
- [x] Comando `forge plan` — agrupa exercícios com séries/reps alvo num plano nomeado (A/B/C)
- [x] Gráfico ASCII de evolução do 1RM ao longo do tempo (`forge chart`)
- [x] Deload automático sugerido após 3 sessões sem progresso
- [x] `forge plan run <plano>` — modo guiado que percorre os exercícios do plano, sugerindo peso e registrando o treino
- [x] Integração com o `habitus` — marcar "treinar" como hábito cumprido automaticamente ao registrar um `forge log`
- [x] Testes de integração cobrindo o fluxo completo (cadastro → múltiplos logs → sugestão → deload → planos)
- [x] Modo TUI com `ratatui` pra visão geral de todos os exercícios

### Curto prazo
*(nenhum item pendente no momento)*

### Médio prazo
*(nenhum item pendente no momento)*

### Longo prazo
*(nenhum item pendente no momento — roadmap original 100% concluído)*

### Ideias futuras
*(itens novos, ainda sem prioridade definida)*
- [x] Path do banco do `habitus` configurável via variável de ambiente (`FORGE_HABITUS_DB`)
- [x] `forge tui` mostrar o gráfico de evolução do exercício selecionado ao apertar Enter, em vez de só a lista
- [x] Múltiplas contas/perfis de usuário no mesmo banco (`forge profile create|list|use|current`)

*(todas as ideias futuras registradas até agora foram implementadas — este projeto está, por ora, com o roadmap 100% em dia)*

## Licença

Projeto pessoal de estudo, sem licença formal definida ainda.

