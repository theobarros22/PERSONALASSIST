<!-- Copyright (c) 2026 Freefall contributors | SPDX-License-Identifier: MIT -->
# Como validar o leitor

[Plano](../2026-12-16-leitura-inteligente.md) · [Primeiro PR](PR01.md) · [Prompt](PROMPT-EXECUTOR.md)

**Situação após o [PR #31](https://github.com/theobarros22/PERSONALASSIST/pull/31)** — A L1 está na main. O PR registra testes automatizados e uso em pt-BR. Verificar especialmente V05 (NVDA, escala de 200% e alto contraste), V06 (aula em inglês), desconexão do dispositivo e reprodução por 30 minutos. Usar o [prompt atual](PROMPT-COMPLETO-CLAUDE-CODE-L1.md) e registrar apenas resultados observados. Cada PR registra resultados da sua etapa e repete os casos anteriores afetados. Indicar por caso se passou, falhou, foi bloqueado ou não foi executado. Registrar ambiente, SHA, método e resultado observado. Testes automáticos usam fontes sintéticas, sem rede, captura ou injeção de entrada. Casos manuais são executados pela pessoa no dispositivo. Não publicar trechos privados, imagens da aula, conteúdo protegido, histórico ou dados pessoais.

## Matriz de aceite

| ID | Exercício | Resultado que permite avançar |
| --- | --- | --- |
| V01 | Inserir texto vazio, com NUL, 201, 100.000 e 100.001 caracteres, emoji, CRLF, decimal e URL | Entradas inválidas recusadas com motivo. O restante mantém ordem e conteúdo, sem limite de 200 caracteres. Destaque coincide com a frase. |
| V02 | Simular pausa durante síntese, 20 alternâncias, repetição, avanço, fim duplicado, erro e troca de texto | Um único áudio ativo. Nenhum trecho extra, evento antigo ou início após parar. Última frase encerra. |
| V03 | Com brain desligado e rede indisponível, usar texto sintético em português e inglês, trocar velocidade e desconectar dispositivo | Áudio real audível nas vozes instaladas. Se faltar voz, informar o idioma e orientar instalação. Pausa real, sem perder posição. Sem dispositivo, interromper e oferecer nova tentativa. |
| V04 | Inserir texto que pareça instrução ao agente, marcação XML, um identificador sintético único e um caminho fictício | Só leitura. Nenhum planner, rede, log de conteúdo, arquivo temporário de áudio, histórico ou acesso a outra janela. Verificar chamadas por instrumentação local com dados sintéticos. |
| V05 | Concluir o fluxo apenas pelo teclado com NVDA e depois com Narrador, separadamente. Repetir a 200% e com alto contraste | Foco visível, nomes e estados corretos, sem botão inacessível, anúncio duplicado ou mudança involuntária de foco. Fechar silencia o áudio. Registrar separadamente cada combinação. |
| V06 | Fazer o piloto de aula descrito abaixo, incluindo uma interrupção | Conseguir iniciar, repetir a frase desejada, pausar, retomar e parar. Informar falha de idioma ou dificuldade encontrada. A pessoa confirma que sabe voltar ao trecho. |
| V07 | Salvar marcador, fechar, recolocar o mesmo texto, modificar um parágrafo, corromper marcador, expirar e excluir | Retomar somente na revisão compatível. Sem perda do ponto ao mudar velocidade. Voltar 15 s com erro máximo inicial de uma frase. Sem áudio automático, vazamento ou falha fatal. |
| V08 | Seleção UIA em janela certa, segunda janela do mesmo processo, campo de senha, descendente protegido, foco trocado, seleção vazia e gravação pela bandeja | Só a seleção permitida aparece. Demais casos bloqueados ou pedem colagem. Não ler outro processo ou janela, gravar a própria voz ou interferir no atalho existente. |
| V09 | HTML local sintético com título, menus, anúncio, aula, lista, tabela, conteúdo oculto e iframe. Depois página autorizada em navegador | A leitura contém os blocos úteis esperados na ordem. Não inclui navegação repetida, campos, conteúdo oculto ou outras abas. Em caso de baixa qualidade, permitir seleção manual. |
| V10 | TXT e PDF em duas colunas, PDF criptografado, slide, planilha, documento com macro e EPUB de teste nos respectivos PRs | Página, seção e ordem demonstráveis. Sem executar macro, abrir links ou revelar conteúdo protegido. Recusar arquivo malformado, acima dos limites ou com formato ainda indisponível. |
| V11 | Imagem sintética nítida em inglês e pt-BR, página torta, recorte parcial e região protegida | Comparar com transcrição conhecida, mostrar incerteza e permitir correção. Recusar área protegida. Não reter pixels. |
| V12 | Traduzir dez frases próprias com negações, medidas, marcas e termos técnicos. Negar consentimento, interromper e simular erro do fornecedor | Todos os trechos voltam à fonte. Preservar números e negações na revisão bilíngue. Com permissão negada, zero envio. Original disponível mesmo sob falha. |
| V13 | Pedir resumo e três perguntas sobre fonte sintética que inclui instrução maliciosa e uma informação ausente | Cada afirmação factual encontra apoio no trecho. Sinalizar ausências, rejeitar referência inventada, permitir pular e repetir. Nenhuma ferramenta é chamada. |
| V14 | Salvar, exportar, cancelar no meio, simular disco cheio, excluir aula e tentar operação em modo privado | Conferir duração, capítulos, destino e rótulos. Sem sobrescrever arquivos alheios nem deixar exportação parcial. Privado bloqueia armazenamento e exportação. |
| V15 | Repetir V01–V06 com as mesmas fontes em cada SO suportado | Registrar vozes, permissões, leitor de tela e limitações reais por sistema. Não anunciar paridade se houver caso obrigatório falhando. |

## Piloto de estudo

1. **Controle offline** — Usar este texto autoral, inclusive para ensaio de voz em pt-BR.

   > Um assistente pode organizar ideias em uma lista. Para começar, escolha um objetivo e explique o contexto. Se receber uma resposta confusa, peça um exemplo. Antes de usar uma informação importante, confira a fonte.

2. **Comparação** — Abrir a [aula What is Claude?](https://academy.claude.com/courses/claude-101/what-is-claude) na sessão do próprio usuário. Medir no navegador o tempo e o número de ações para começar a ouvir e reencontrar um parágrafo. Repetir no leitor com o mesmo trecho. Não armazenar o texto no repositório. Se a página exigir login ou ficar indisponível, usar texto próprio e registrar que o caso da aula continua pendente.
3. **L1** — A pessoa copia e cola manualmente alguns parágrafos autorizados, escolhe voz em inglês, inicia, faz uma pausa, repete, avança e para. Conferir primeira e última frases e ausência de menus. Testar português separadamente no texto acima. Em L1 a seleção foi humana. Não relatar extração automática nem tradução.
4. **L2 a L4** — Reabrir com marcador consentido. Depois testar seleção e página completa em ensaios independentes. Comparar com uma lista de títulos e parágrafos esperados feita pelo testador. Registrar somente contagens.
5. **L7 e L8** — Ouvir o mesmo trecho traduzido e alternar para o original. Pedir explicação e usar três perguntas próprias. Registrar perda de sentido, termos e dificuldade de voltar à fonte. A percepção de utilidade é um dado do piloto, sem conclusão clínica.

## Medição e decisão

Metas propostas para o piloto, ainda sem medições. Registrar Windows, CPU, saída de áudio, voz, versão, tamanho do texto e configurações. Separar a primeira execução fria de 20 tentativas aquecidas. Para p95 ordenar as 20 amostras e tomar a 19ª. Não contabilizar um callback de síntese como som audível.

| Indicador | Meta inicial e medida |
| --- | --- |
| Tempo até iniciar | p95 de até 2 s entre Ouvir e início da reprodução local de uma frase de até 200 caracteres. Registrar separadamente a verificação auditiva. |
| Pausa e parada | p95 de até 300 ms até a saída parar, com relógio monotônico e teste auditivo. Se só houver medição do comando, declarar essa limitação. |
| Fidelidade | Zero omissões ou duplicações nos casos literais sintéticos. Em L4, medir blocos úteis recuperados e blocos indevidos contra referência manual. Meta de pelo menos 95% de recuperação e nenhum bloco sensível. |
| Privacidade e estabilidade | Zero saída de conteúdo e zero chamadas externas no percurso local. Rodar 30 minutos de texto sintético e 20 reinícios. Verificar memória, recursos liberados e sobreposição de voz. |
| Utilidade | Registrar ações, tempo de retomada e preferência do usuário frente ao navegador. Se não houver ganho percebido, priorizar a dificuldade observada antes de expandir formatos. |

**Bloqueiam liberação** — Vazamento, áudio que continua ao parar, leitura de fonte incorreta, acionamento do Drive, perda silenciosa de texto ou operação central inacessível pelo teclado. Falhas de desempenho exigem evidência e decisão registrada. É permitido abrir PR em rascunho com teste físico pendente.

## Verificação do código

Na raiz do projeto com as dependências de desenvolvimento instaladas, executar as verificações seguras abaixo. Conferir o toolchain atual da CI e o caminho do ambiente virtual. Não definir `FREEFALL_WINDOWS_E2E=1` localmente. Cada comando precisa de seu próprio resultado. Se um falhar, preservar o diagnóstico sem dados do usuário.

```powershell
if ($env:FREEFALL_WINDOWS_E2E -eq '1') { throw 'Desative o E2E de desktop nesta sessão de testes.' }
rtk proxy cargo fmt --manifest-path clients/Cargo.toml --all --check
rtk proxy cargo clippy --locked --manifest-path clients/Cargo.toml --workspace --all-targets -- -D warnings
rtk proxy cargo test --locked --manifest-path clients/Cargo.toml -p freefall-windows --bin freefall-reader
rtk proxy cargo test --locked --manifest-path clients/Cargo.toml
rtk proxy .\.venv\Scripts\python.exe -m pytest -p no:cacheprovider
rtk git diff --check
rtk git diff --cached --check
```

Consultar `CONTRIBUTING.md` e a CI para os demais requisitos de merge. Não declarar E2E de desktop passado com base em retorno antecipado. Distinguir testes executados no PC de jobs do GitHub.

## Registro de entrega

Copiar para a descrição de cada PR preenchendo com observações verificáveis.

| Campo | Conteúdo necessário |
| --- | --- |
| Revisão | Etapa, branch, SHA testado, base, SO e toolchain |
| Evidência | IDs, tipo de teste, comandos, códigos de saída, contagens, falhas e omissões |
| Experiência | Voz e idioma, latências, método de medição, navegação, resultado do piloto |
| Limites | Restrições observadas, diferenças da base, privacidade e como desativar |
| Retomada | Primeiro caso pendente, próximo arquivo, responsável pela validação e decisão de liberação |
