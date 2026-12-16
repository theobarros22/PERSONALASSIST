<!-- Copyright (c) 2026 Freefall contributors | SPDX-License-Identifier: MIT -->
# Leitura Inteligente • Plano de implementação do PERSONALASSIST

**Objetivo** — Permitir que uma pessoa ouça uma aula, se afaste da tela, volte ao trecho certo e revise o que aprendeu. O primeiro alvo é Windows com voz local em português brasileiro e inglês. A experiência deve funcionar inteiramente por teclado e coexistir com leitor de tela.

**Arquitetura proposta** — O cliente Rust mantém texto, fila, posição e reprodução no dispositivo. O usuário escolhe a fonte. A leitura literal funciona com o brain desligado. Tradução, explicação e revisão entram como transformações separadas, com consentimento próprio. O cliente Swift e o Linux entram depois da validação do fluxo Windows.

**Estado em 16/12/2026** — Especificação e roteiro de testes. Nenhuma etapa de produto abaixo foi validada por este plano. Referência do código [main em 010d713](https://github.com/theobarros22/PERSONALASSIST/tree/010d7130844b427b4396787f7996e50feb2fe846). Acompanhe pelo [prompt atual do Claude Code](leitura-inteligente/PROMPT-COMPLETO-CLAUDE-CODE-L1.md), pelo [primeiro PR](leitura-inteligente/PR01.md) e pela [matriz de validação](leitura-inteligente/VALIDACAO.md). Se disponível, use `executing-plans` para executar uma etapa por vez.

## Decisão de produto

O teste de valor é simples. A pessoa deve conseguir ouvir a [aula What is Claude?](https://academy.claude.com/courses/claude-101/what-is-claude), repetir o parágrafo que perdeu e continuar no dia seguinte. Primeiro medimos esse percurso contra a leitura em voz alta do navegador, com o mesmo trecho e velocidade. Só ampliamos escopo quando houver uma dificuldade concreta a resolver.

| Quero… | Comportamento esperado | Primeira entrega |
| --- | --- | --- |
| Ouvir o texto sem perder partes | Prévia, voz por idioma, frases na ordem, pausa e repetição | L1 |
| Retomar depois de uma distração | Histórico opcional, título anterior, voltar 15 s e foco na frase | L2 |
| Ouvir a seleção ou uma página limpa | Seleção antes de página inteira, sem menus ou anúncios na leitura contínua | L3–L4 |
| Estudar um documento ou uma imagem | Extração nativa primeiro, OCR local autorizado quando necessário | L5–L6 |
| Entender inglês em português | Faixas original e tradução alinhadas, com retorno imediato à fonte | L7 |
| Revisar por áudio | Explicação, resumo e perguntas referenciadas, com pausas para responder | L8 |
| Levar a aula para outra ocasião | Biblioteca local, capítulos e exportação sob demanda | L9 |

**Cortes deliberados.** Nenhuma promessa de ler qualquer aplicativo. DRM, páginas protegidas, canvas sem texto, aplicativos sem acessibilidade e documentos complexos exigem tratamento explícito. Vídeo sem transcrição fica fora. Não responder provas, preencher formulários, marcar curso como concluído, rolar páginas automaticamente ou simular atividade. O leitor complementa a tecnologia assistiva do sistema.

## Evidência do repositório e limites

Todos os caminhos abaixo são relativos à raiz na revisão de referência. Confira novamente antes de editar.

| Evidência conferida | Decisão |
| --- | --- |
| `clients/windows/Cargo.toml` declara os binários do cliente e da fixture e fixa `windows = 0.62.2`. `clients/Cargo.toml` usa Rust 2024 | Acrescentar um binário piloto no pacote atual, com lógica testável em qualquer SO e adaptadores protegidos por `cfg(windows)`. Não criar um segundo workspace ou servidor. |
| `clients/windows/src/win/tray.rs:1–4,360,464` implementa Ctrl+Espaço e o menu. `clients/core/src/audio.rs:1–8` e `src/freefall/audio/local_speech.py:5–7` tratam a entrada e a transcrição | Preservar o atalho de gravação. O leitor precisa de síntese e saída de áudio próprias. |
| `app/Sources/FreefallClient/Speech.swift:6–14,63–86` já usa síntese local e fila de fala | Consultar o contrato Swift para a futura paridade. Provar interrupção de fila e impedir fala simultânea. |
| `clients/windows/src/uia.rs:80–90,134–149` limita valores a 200 caracteres e trata senhas. `clients/windows/src/win/ax.rs` coleta dados para automação | Reaproveitar a política de proteção. Criar caminho somente de leitura para texto longo. Nunca elevar o limite do agente nem narrar a árvore inteira. |
| `clients/windows/src/lib.rs` e `win/capture.rs` distinguem tela e captura privada. [PR 29](https://github.com/theobarros22/PERSONALASSIST/pull/29) trata o recorte por janela | Conferir o estado do PR antes de L3 e L6. Validar a janela exata mesmo quando várias têm o mesmo processo. Não ampliar para monitor ao falhar. |
| `clients/core/src/transport.rs:73–105` exige loopback e Bearer. [PR 4](https://github.com/theobarros22/PERSONALASSIST/pull/4) e [PR 5](https://github.com/theobarros22/PERSONALASSIST/pull/5) já foram integrados | Não abrir `/v1/session` para ler. Proibir o envio do material ao planejador. Qualquer futura mudança de protocolo tem revisão independente. |
| `CONTRIBUTING.md` e `.github/workflows/ci.yml` definem testes offline, versões fixas, CI e regras de segurança | Manter estes requisitos e a [licença MIT](../../../LICENSE). Preservar avisos existentes. Incluir aviso e identificador MIT em arquivos novos. |

## Fluxo de uso e acessibilidade

1. Abrir **Leitura**, escolher **Colar**, **Ler seleção**, **Página**, **Arquivo** ou **Região** conforme a versão. Mostrar apenas opções disponíveis. A colagem inicial é feita pela pessoa em um campo de texto comum.
2. Mostrar origem, idioma, seção inicial, tamanho e destino dos dados antes de tocar. A pessoa confirma o trecho e seleciona a voz. Texto em inglês continua em inglês até que seja pedida tradução.
3. Oferecer um painel compacto e uma janela expandida com frases, estrutura e progresso. Acompanhar a frase apenas dentro do leitor. Manter a janela original intacta.
4. Permitir parar instantaneamente, escutar novamente, seguir por seção ou fazer uma pausa após um bloco configurável de 2, 5 ou 10 minutos. O padrão é contínuo. Evitar corte no meio da frase.
5. Ao voltar, oferecer **Retomar**, **Repetir o último parágrafo** e **Recomeçar** se existir marcador válido. Nunca tocar sozinho ao abrir o computador.

Esboço da janela expandida na etapa de estudo. L1 implementa só o subconjunto do [roteiro inicial](leitura-inteligente/PR01.md).

```text
Leitura                           [Recolher] [Fechar]
Aula 1   •   Seção 2 de 4         [Escolher fonte]
[Original] [Tradução] [Explicação]      Voz • pt-BR
Frase 7 de 24                     02:10 de 07:30
┌───────────────────────────────────────────────────┐
│ O leitor mantém o trecho atual em destaque.       │
└───────────────────────────────────────────────────┘
[Voltar 15 s] [Pausar] [Repetir] [Próxima] [Parar]
[Velocidade 1,0×] [Marcar] [Foco] [Revisar seção]
Processamento local              [Apagar esta aula]
```

- Controles nativos com nome acessível, função, estado, foco visível e ordem de Tab previsível. Espaço e Enter atuam no botão focado. Esc para a leitura na janela. Não interceptar teclas no editor, no sistema ou no leitor de tela. Atalhos adicionais devem ser configuráveis.
- Respeitar escala de 200%, alto contraste e preferência por movimento reduzido. Frase atual com indicador textual além da cor. Nunca deslocar o foco do teclado a cada frase. Permitir desligar a rolagem automática.
- Com NVDA e Narrador, anunciar ações e erros uma vez. Não ecoar cada avanço automático nem misturar a fala do assistente com a do leitor. Oferecer **Onde estou?** para ouvir título, seção, posição e modo.
- Cabeçalhos são destinos navegáveis. Anunciar listas com contagem, links pelo nome, imagens pelo texto alternativo e tabelas por cabeçalho e célula. Soletrar siglas e ler URLs completas só por escolha. Preservar notas, fórmulas e código acessíveis sob demanda. Informar lacunas em vez de inventar descrição.
- Voz opcional após L3, limitada a comandos locais conhecidos como “pausar leitura”, “repita a frase” e “próxima seção”. Usar o fluxo de gravação já existente por ação explícita, pausar a fala ao gravar, descartar comandos ambíguos e evitar que o próprio áudio dispare uma ação. Sem escuta permanente ou encaminhamento ao Drive.

## Contratos internos propostos

```text
Fonte explicitamente escolhida → prévia local → blocos ordenados → frases
                                                │
                              original ou faixa derivada autorizada
                                                ↓
                           sintetizar uma frase → reproduzir → avançar
                                                ↓
                           posição em memória → marcador opcional
```

Criar só os tipos usados na etapa atual. Estes campos orientam o desenho interno e não são eventos do protocolo.

| Objeto | Dados e invariantes |
| --- | --- |
| Documento | Identificador aleatório em memória, tipo de fonte, revisão, idioma confirmado e blocos. URLs sem parâmetros ou fragmentos apenas quando indispensáveis e autorizadas. |
| Bloco | ID estável na revisão, ordem, tipo, idioma, seção e âncora de origem como página, nó ou intervalo. Texto original imutável. Guardar mapeamento da versão limpa para a fonte. |
| Frase | ID do bloco, ordinal e intervalo de bytes UTF-8 válido. Converter para UTF-16 só na borda Windows. Nunca usar o índice UTF-8 diretamente no controle nativo. |
| Faixa | Original, tradução, explicação, resumo ou perguntas. Derivação aponta para os IDs de origem e pode agrupar várias frases. A troca de faixa conserva a âncora ou pede escolha explícita. |
| Reprodução | Geração da sessão, faixa, índice, posição real do áudio, velocidade, voz e estado. Uma saída ativa por vez. Duração desconhecida fica em branco até ser medida ou é rotulada como estimativa. |
| Marcador L2 | Versão do formato, identificador local associado ao conteúdo, revisão, âncora, faixa e instante. Sem corpo ou áudio por padrão. Sem correspondência exata, pedir nova seleção. |
| Falha | Categoria local e ação recuperável. Exemplos incluem voz ausente, documento bloqueado, idioma não disponível, áudio desconectado e permissão revogada. Nunca expor o trecho em erros. |

**Concorrência.** `Vazio → Pronto → Preparando → Tocando ⇄ Pausado → Concluído`. Parar volta a Pronto no início. Falha passa a Erro e mantém a última âncora válida para nova tentativa. Pausar durante síntese retém o resultado sem iniciar áudio. Só o evento de fim de reprodução válido avança. Troca de documento, repetição, salto, parada e fechamento invalidam a geração anterior antes de liberar mídia. Descartar callbacks atrasados, inclusive de erro. Bloqueio do computador e perda do dispositivo pausam sem retomada automática. Preparar no máximo uma frase adiante somente se medições justificarem.

**Privacidade.** Nenhum monitor de clipboard, scraping de sessão, cookie, histórico do navegador, captura global ou execução de instrução contida no texto. O leitor não invoca ferramentas, não injeta entrada e não tem capacidade de Drive. Campos protegidos ou de natureza desconhecida falham de modo fechado. Colagem manual é conteúdo escolhido pelo usuário, sem garantia de detectar segredos. Anunciar o risco de leitura em ambiente compartilhado. No modo privado, proibir saídas remotas, persistência e exportação. Se o estado de privacidade for desconhecido, manter apenas a leitura local efêmera.

## Entregas em ordem

Cada caixa representa uma entrega revisável, com testes primeiro, PR pequeno e evidência registrada. As interfaces futuras são propostas, sujeitas aos testes de viabilidade. Só iniciar uma nova etapa após os critérios da etapa anterior ou decisão registrada de separá-la.

### Fase 1 • Leitor universal

- [ ] **L1 — Leitor local por colagem.** Seguir [PR01](leitura-inteligente/PR01.md). Binário Windows iniciado expressamente, texto manual, voz local do idioma escolhido, controles básicos e destaque de frase. Aprovar com V01–V06. Mostrar o que foi realmente ouvido no piloto, sem expor o conteúdo.
- [ ] **L2 — Retomada e foco.** Acrescentar `clients/windows/src/reader/progress.rs` e `reader/timeline.rs`. Testar primeiro fechamento e reabertura com a mesma entrada, documento alterado, dados corrompidos e mudança de velocidade. Salvar apenas por escolha, no perfil do usuário, com proteção do Windows, escrita atômica e opção de excluir tudo. Reapresentar o mesmo texto para retomar sem guardar cópia. Guardar no máximo 30 marcadores por 30 dias como política inicial ajustável. Usar durações reais por frase para voltar 15 segundos, inclusive cruzando limites. Se faltarem tempos, oferecer “frase anterior”. Entregar mini player, blocos de foco e marcador manual. Aprovar com V07.
- [ ] **L3 — Seleção em aplicativos e bandeja.** Em `clients/windows/src/win/reader_selection.rs` consultar [UI Automation GetSelection](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationclient/nf-uiautomationclient-iuiautomationtextpattern-getselection) em tarefa limitada, com tratamento de seleção vazia ou múltipla. Solicitar a seleção antes de mudar o foco, por comando configurável explícito. Fixar identidade de janela, processo e instante de criação, validar origem e ancestrais antes de acessar o texto e revalidar ao concluir. Em caso de dúvida, oferecer colagem. Sem Ctrl+C sintético. Integrar `src/tray.rs`, `src/win/tray.rs`, `src/lib.rs` e empacotamento Windows somente agora. Reusar o mesmo código de janela no cliente, sem dois players. Testar desativação, gravação e leitura sem interferência. Aprovar V08.

### Fase 2 • Páginas, documentos e visão

- [ ] **L4 — Página completa no navegador.** Medir primeiro o texto estruturado exposto pelo navegador via acessibilidade. Se a ordem ou cobertura for insuficiente, propor extensão em `clients/reader-extension/` em PR próprio, com revisão de segurança. Só aba ativa, gesto do usuário, permissão temporária, origem validada, mensagens com tamanho limitado e integração local restrita à extensão autorizada. Sem porta HTTP pública. Preferir `main`, `article`, títulos e listas. Remover scripts, formulários, elementos ocultos e navegação repetida. Mostrar prévia e permitir corrigir seleção. Nenhuma busca autônoma de URL, iframe privado ou página seguinte. Aprovar V09.
- [ ] **L5 — Arquivos.** Começar em `clients/windows/src/reader/import/` com TXT UTF-8 e PDF com texto. Em PRs separados, DOCX, PPTX, XLSX e EPUB sem DRM. E-mail primeiro pela seleção. Usar apenas arquivos escolhidos, pastas temporárias restritas e analisador isolado quando houver conteúdo complexo. Antes de incluir bibliotecas, revisar licença, manutenção, limites e peso. Impedir macros, links externos, entidades externas, fórmulas executáveis e extração fora do diretório. Para planilhas pedir aba e intervalo, para slides manter ordem e notas opcionais, para PDFs marcar páginas e validar colunas. Limites iniciais de 25 MiB, 200 páginas por lote e 100 MiB descompactados. Acima disso pedir intervalo ou recusar, sem cortar silenciosamente. Aprovar V10.
- [ ] **L6 — OCR e imagens.** Adicionar `clients/windows/src/win/reader_ocr.rs` após prova local de idiomas disponíveis. Usar imagem escolhida, página sem texto ou recorte explicitamente confirmado da janela autorizada. Não recorrer a OCR diante de campo bloqueado, proteção ou falha de permissão. Verificar a prévia, corrigir rotação, ordenar linhas e indicar texto incerto. Sem indicador confiável de confiança, pedir revisão visual ou assistência antes de usar como fonte fiel. Liberar pixels após extração. Aprovar V11.

### Fase 3 • Estudo assistido

- [ ] **L7 — Tradução para pt-BR.** Em `clients/windows/src/reader/tracks.rs` mapear trechos por IDs. Validar primeiro com fornecedor falso e textos bilíngues próprios. Avaliar qualidade e licença de tradução local antes de escolher motor. Só oferecer serviço externo após consentimento específico para aquela ação, com trecho, fornecedor, custo estimado ou aviso de custo desconhecido e opção de cancelar. Só texto mínimo. Reutilizar gestão de credenciais e regras de `src/freefall/providers/` se houver integração com o brain. Exigir proposta revisada para transporte autenticado, limites e compatibilidade antes de qualquer transmissão. Manter números, siglas e termos técnicos, alternar original/tradução, identificar falhas e permitir repetição de um bloco. Aprovar V12.
- [ ] **L8 — Tutor e revisão.** Em `clients/windows/src/reader/study.rs` criar ações separadas para simplificar, resumir, exemplificar e perguntar. Cada resposta remete a blocos válidos e pode dizer “não encontrei no trecho”. Validar referências, conferir fidelidade manualmente, rejeitar saídas fora do formato e rotular áudio transformado. Começar com três perguntas por seção, esperar resposta ou pulo, explicar com a fonte. Respostas do aluno só saem do dispositivo com autorização separada. Sem ferramentas, automação de curso ou geração automática de respostas a avaliações reais. Aprovar V13.

### Fase 4 • Biblioteca e outras plataformas

- [ ] **L9 — Biblioteca e exportação.** Em `clients/windows/src/reader/library.rs` guardar conteúdo somente ao escolher “Salvar aula”, com exclusão por item e total. Separar cópia, marcador e arquivos exportados. Mostrar capítulos, duração medida, origem e tipo de faixa. Validar direitos de uso e destino, exportar WAV primeiro, MP3 após testar codificador e licenças. Oferecer audiolivro por capítulos e podcast identificado como adaptação. Não redistribuir materiais. Cancelamento remove apenas o temporário criado pela operação. Aprovar V14.
- [ ] **L10 — Paridade.** Só depois de duas implementações justificarem a extração, mover a parte portátil Rust para `clients/core/src/reader.rs`. Linux em `clients/linux/src/` com prova de voz local e permissões por ambiente. macOS em `app/Sources/FreefallClient/` aproveitando `Speech.swift`. Reusar os mesmos casos sintéticos, sem exigir um serviço novo ou ponte de linguagem antecipada. Publicar matriz real de suporte por plataforma e testar leitor de tela nativo. Aprovar V15.

## Liberação, custo e retomada

O piloto exige voz instalada e independe de API paga. Medir latência, memória e qualidade antes de considerar dependências. Para funções externas, apresentar custo por ação e limite de gasto antes de habilitar. Sem telemetria remota. Nenhum prazo ou custo de fornecedor está contratado.

Até L2 o binário é acessado manualmente, fora do instalador. Em L3 disponibilizar em preferências, inicialmente desligado. Desativar deve interromper áudio, invalidar tarefas, liberar atalhos e remover entrada da bandeja sem tocar em credenciais ou marcadores. Dados gravados precisam de exclusão separada e explícita. Reverter o PR do módulo se houver regressão no cliente normal. Não alterar handshake, consentimento ou controle do computador para acomodar o leitor.

**Retomada após o [PR #31](https://github.com/theobarros22/PERSONALASSIST/pull/31)** — O leitor local já foi integrado em [73d2692](https://github.com/theobarros22/PERSONALASSIST/commit/73d26924cf566e168e7d2a369584a244a3363909). L1 continua aberta para validação. Conferir V05, V06, perda do dispositivo e estabilidade de 30 minutos no [roteiro de testes](leitura-inteligente/VALIDACAO.md). Os testes anteriores estão no PR. A criação do binário e os roteiros de implementação originais ficam como referência histórica.
