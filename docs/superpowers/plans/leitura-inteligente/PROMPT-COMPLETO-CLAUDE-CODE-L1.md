<!-- Copyright (c) 2026 Freefall contributors | SPDX-License-Identifier: MIT -->

# Leitura Inteligente • Claude Code • Windows L1

A implementação entrou na main pelo [PR #31](https://github.com/theobarros22/PERSONALASSIST/pull/31). Use o bloco abaixo para concluir a validação. A [versão original de implementação](https://github.com/theobarros22/PERSONALASSIST/blob/fce670dd51f0462a56f978abefbd8c9cf69201ea/docs/superpowers/plans/leitura-inteligente/PROMPT-COMPLETO-CLAUDE-CODE-L1.md) fica disponível para consulta.

```text
# MISSÃO — VALIDAR A LEITURA INTELIGENTE L1 DO PERSONALASSIST

Trabalhe em português do Brasil. O leitor já está na main.
Parta do código existente e dos resultados registrados no PR #31.
https://github.com/theobarros22/PERSONALASSIST/pull/31

Confirme a revisão atual e execute os testes da L1. Comece pelas
pendências de V05 (NVDA, escala de 200% e alto contraste) e V06
(aula em inglês com voz compatível). Verifique também perda do
dispositivo e reprodução contínua por 30 minutos. Só corrija
falhas reproduzidas. Não recrie o leitor nem inicie a L2.

O PR #31 registra 36 testes do leitor e um ensaio auditivo em
pt-BR. Confirme o leitor de tela usado. Separe o que já foi
relatado das novas medições. Sem testador ou voz adequada,
documente o impedimento e prossiga com os demais casos.

--------------------------------------------------
1. REPOSITÓRIO E DOCUMENTAÇÃO OBRIGATÓRIA
--------------------------------------------------

REPOSITÓRIO PRINCIPAL
https://github.com/theobarros22/PERSONALASSIST

PR DO PLANEJAMENTO
https://github.com/theobarros22/PERSONALASSIST/pull/30

BRANCH DA DOCUMENTAÇÃO
docs/intelligent-reading

COMMIT DO PLANO ORIGINAL (referência histórica)
6be571fb9e95232e9d82ccbc320071c1bd248438

Leia integralmente os documentos abaixo antes de começar.

01. PLANO COMPLETO DE IMPLEMENTAÇÃO
https://github.com/theobarros22/PERSONALASSIST/blob/6be571fb9e95232e9d82ccbc320071c1bd248438/docs/superpowers/plans/2026-12-16-leitura-inteligente.md

02. ROTEIRO TÉCNICO DA PRIMEIRA IMPLEMENTAÇÃO
https://github.com/theobarros22/PERSONALASSIST/blob/6be571fb9e95232e9d82ccbc320071c1bd248438/docs/superpowers/plans/leitura-inteligente/PR01.md

03. MATRIZ DE TESTES E VALIDAÇÃO
https://github.com/theobarros22/PERSONALASSIST/blob/6be571fb9e95232e9d82ccbc320071c1bd248438/docs/superpowers/plans/leitura-inteligente/VALIDACAO.md

04. PROMPT ORIGINAL DO EXECUTOR
https://github.com/theobarros22/PERSONALASSIST/blob/6be571fb9e95232e9d82ccbc320071c1bd248438/docs/superpowers/plans/leitura-inteligente/PROMPT-EXECUTOR.md

05. CONTEXTO E COORDENAÇÃO ENTRE AGENTES
https://github.com/theobarros22/PERSONALASSIST/blob/6be571fb9e95232e9d82ccbc320071c1bd248438/docs/superpowers/plans/leitura-inteligente/AVISO-CLAUDE-CODE.md

Use as versões da main em docs/superpowers/plans/ para o trabalho
atual. Os cinco links acima preservam o contexto do primeiro PR.
O aviso de coordenação e as etapas de criação são históricos.
Siga as instruções atuais de validação e registre as evidências.

--------------------------------------------------
2. VISÃO DO PRODUTO
--------------------------------------------------

O PERSONALASSIST é um assistente pessoal de inteligência artificial
que opera diretamente no computador do usuário.

Estamos ampliando suas capacidades para transformar o aplicativo
em uma ferramenta de acessibilidade, aprendizagem, produtividade
e autonomia.

O módulo de Leitura Inteligente permitirá que as pessoas escutem
conteúdos que normalmente precisariam ler.

Público prioritário:

- Pessoas com TDAH.
- Pessoas com dificuldades de concentração.
- Pessoas com deficiência visual ou baixa visão.
- Estudantes.
- Profissionais que precisam consumir muitos documentos.
- Pessoas que preferem aprender por áudio.

Queremos proporcionar uma experiência simples, confortável,
acessível e com o mínimo possível de distrações.

--------------------------------------------------
3. CASO REAL QUE MOTIVOU O PROJETO
--------------------------------------------------

Utilize como referência esta aula:

https://academy.claude.com/courses/claude-101/what-is-claude

O usuário precisa estudar para obter certificações, mas encontra
dificuldade em permanecer concentrado durante a leitura de textos
extensos.

Queremos que futuramente ele possa solicitar:

"Leia esta página para mim."

"Traduza esta aula para português e leia."

"Repita o último parágrafo."

"Continue de onde paramos ontem."

"Explique esse trecho de maneira mais simples."

"Faça perguntas para verificar se eu entendi."

Essa é a visão completa do produto.

Nesta revisão, valide exclusivamente a base local
de leitura e reprodução de textos.

--------------------------------------------------
4. ARQUITETURA ATUAL
--------------------------------------------------

O projeto é baseado no Freefall e utiliza:

- Python para o brain.
- Rust para os clientes Windows e Linux.
- Swift para o aplicativo macOS.
- WebSocket autenticado para comunicação de sessão.
- Windows UI Automation.
- Integrações nativas com o Windows.
- GitHub Actions para verificações automáticas.

Preserve a arquitetura existente e a licença MIT.

Antes de desenvolver, estude principalmente:

- clients/windows/README.md
- clients/windows/src/bin/reader.rs
- clients/windows/src/reader/mod.rs
- clients/windows/src/reader/voice.rs
- clients/windows/src/reader/window.rs
- clients/windows/Cargo.toml
- clients/Cargo.toml
- clients/windows/src/lib.rs
- clients/windows/src/main.rs
- clients/windows/src/bin/fixture.rs
- clients/windows/src/win/tray.rs
- clients/windows/src/win/ax.rs
- clients/windows/src/uia.rs
- clients/core/src/audio.rs
- clients/core/src/transport.rs
- app/Sources/FreefallClient/Speech.swift
- src/freefall/audio/local_speech.py
- CONTRIBUTING.md
- LICENSE
- .github/workflows/ci.yml

Identifique o que pode ser reaproveitado.

Não confunda o mecanismo existente de reconhecimento de voz
com o mecanismo de síntese de voz necessário para a leitura.

--------------------------------------------------
5. PREPARAÇÃO DO AMBIENTE
--------------------------------------------------

Antes de editar qualquer arquivo:

1. Verifique o estado atual do repositório.
2. Consulte os PRs abertos.
3. Atualize as referências remotas.
4. Identifique a versão atual da main.
5. Verifique se outro agente iniciou trabalho equivalente.
6. Preserve todas as alterações existentes de terceiros.
7. Utilize um checkout limpo e isolado.
8. Crie uma branch exclusiva a partir de origin/main.

BRANCH SUGERIDA

test/reader-l1-windows

Não utilize a branch de documentação como base de código.
Consulte os documentos diretamente pelo GitHub enquanto
o PR #30 estiver aberto.

Utilize preferencialmente o disco de projetos H: ou outro
disco de dados disponível.

Não crie projetos, builds ou dependências no disco C:.

Siga as instruções locais de AGENTS.md, Graphify, RTK e
Ponytail quando estiverem disponíveis.

--------------------------------------------------
6. PRIMEIRA ETAPA — L1
--------------------------------------------------

Valide o leitor Windows existente nos cenários abaixo.

Nome técnico do executável:

freefall-reader.exe

O aplicativo deverá permitir que o usuário:

- Abra uma janela de leitura.
- Cole um texto.
- Escolha uma voz instalada.
- Escolha o idioma disponível.
- Inicie a leitura.
- Pause e continue.
- Repita a frase atual.
- Avance para a próxima frase.
- Ajuste a velocidade.
- Interrompa completamente a reprodução.
- Acompanhe visualmente o trecho que está sendo lido.

O leitor deverá funcionar:

- Sem internet.
- Sem chave de API.
- Sem necessidade do brain estar iniciado.
- Sem assinatura.
- Sem consumo de tokens.
- Sem envio de documentos para terceiros.
- Sem armazenamento permanente nesta etapa.

O primeiro resultado deve ser um aplicativo Windows funcional,
com interface gráfica, utilizável por uma pessoa comum.

--------------------------------------------------
7. MOTOR DE SÍNTESE DE VOZ
--------------------------------------------------

Priorize tecnologias nativas do Windows.

Confira as APIs já usadas pelo leitor:

Windows.Media.SpeechSynthesis.SpeechSynthesizer

https://learn.microsoft.com/en-us/uwp/api/windows.media.speechsynthesis.speechsynthesizer

Windows.Media.Playback.MediaPlayer

https://learn.microsoft.com/en-us/uwp/api/windows.media.playback.mediaplayer

Utilize a dependência windows-rs já existente no projeto
quando tecnicamente possível.

Avalie a necessidade das funcionalidades:

- Media_SpeechSynthesis
- Media_Playback
- Media_Core
- Storage_Streams

Confirme a disponibilidade real das APIs em um executável
Windows desktop.

Caso o mecanismo WinRT apresente incompatibilidade comprovada,
avalie Microsoft SAPI como alternativa local.

Evite manter dois motores de síntese na primeira versão.

REQUISITOS

- Enumerar as vozes realmente disponíveis.
- Exibir nome e idioma de cada voz.
- Priorizar português brasileiro quando compatível.
- Suportar inglês quando houver uma voz instalada.
- Permitir seleção manual.
- Permitir alteração de velocidade.
- Interromper corretamente a reprodução.
- Evitar sobreposição de áudio.
- Liberar os recursos ao fechar.
- Informar quando uma voz necessária estiver ausente.

Não substituir tradução por mudança de pronúncia.
Uma voz brasileira lendo inglês não constitui tradução.

Não instalar vozes ou ativar serviços externos sem autorização.

--------------------------------------------------
8. MOTOR DE PROCESSAMENTO DE TEXTO
--------------------------------------------------

Valide o componente existente quanto a:

- Normalização segura do texto.
- Segmentação em parágrafos.
- Segmentação em frases.
- Preservação de pontuação.
- Preservação de números e casas decimais.
- Tratamento de abreviações.
- Tratamento de caracteres Unicode.
- Tratamento de acentuação brasileira.
- Preservação de URLs.
- Mapeamento entre texto original e frase reproduzida.

O motor deverá aceitar até 100 mil caracteres nesta versão.

Textos acima do limite devem apresentar mensagem clara,
sem truncamento silencioso.

Não utilize o limite existente de 200 caracteres da árvore
de acessibilidade como limite do leitor.

Não altere essa proteção existente.

Verifique a segmentação de trechos longos com limites seguros
e mantenha a correspondência necessária para o destaque visual.

--------------------------------------------------
9. MOTOR DE REPRODUÇÃO
--------------------------------------------------

Confira as transições da máquina de estados existente:

VAZIO
PRONTO
PREPARANDO
REPRODUZINDO
PAUSADO
CONCLUÍDO
ERRO

A reprodução deverá ser controlada independentemente da
interface gráfica.

Requisitos fundamentais:

- Apenas uma reprodução ativa por vez.
- Pausa sem perda da posição.
- Retomada sem duplicação.
- Repetição correta da frase.
- Avanço correto.
- Cancelamento imediato.
- Descarte de eventos atrasados.
- Tratamento de perda do dispositivo de áudio.
- Encerramento seguro da aplicação.
- Nenhum travamento da interface durante a síntese.

Utilize identificadores de geração para impedir que eventos
de reproduções canceladas afetem uma leitura nova.

Não sintetize todo o documento de uma vez.

Comece pela frase atual e só implemente pré-carregamento
adicional se as medições demonstrarem necessidade.

--------------------------------------------------
10. INTERFACE GRÁFICA E EXPERIÊNCIA DO USUÁRIO
--------------------------------------------------

Avalie a acessibilidade e a clareza da janela nativa existente.

Priorize facilidade de utilização e baixa carga cognitiva.

Referência conceitual:

┌───────────────────────────────────────────────────┐
│ PERSONALASSIST                 Leitura Inteligente│
├───────────────────────────────────────────────────┤
│                                                   │
│ Texto da aula                                     │
│ ┌───────────────────────────────────────────────┐ │
│ │                                               │ │
│ │ Cole aqui o texto que deseja ouvir...         │ │
│ │                                               │ │
│ │ A frase atual deverá aparecer em destaque.    │ │
│ │                                               │ │
│ └───────────────────────────────────────────────┘ │
│                                                   │
│ Voz: Português Brasil       Velocidade: 1,0x      │
│                                                   │
│ Frase 03 de 24                                    │
│ ━━━━━━━━━━────────────────────────────────────    │
│                                                   │
│ [Ouvir] [Pausar] [Repetir] [Próxima] [Parar]     │
│                                                   │
│ Processamento local                               │
└───────────────────────────────────────────────────┘

A interface deverá oferecer:

- Campo multilinha.
- Seletor de voz.
- Controle de velocidade.
- Indicador de progresso.
- Destaque sincronizado da frase.
- Botões facilmente identificáveis.
- Mensagens de erro compreensíveis.
- Suporte a redimensionamento.
- Navegação integral pelo teclado.

Velocidades iniciais desejadas:

0,75x
1,0x
1,25x
1,5x

Confirme os limites reais do motor escolhido.

Evite animações excessivas, efeitos desnecessários e elementos
que desviem a atenção do conteúdo.

--------------------------------------------------
11. ACESSIBILIDADE OBRIGATÓRIA
--------------------------------------------------

Este módulo terá como público pessoas com diferentes
necessidades de acessibilidade.

Verifique cada item e registre os resultados:

- Navegação pelo teclado.
- Ordem lógica de Tab.
- Foco visual evidente.
- Compatibilidade com alto contraste.
- Suporte a escala de 200%.
- Nomes acessíveis nos controles.
- Indicação textual de estado.
- Compatibilidade com NVDA.
- Compatibilidade com Narrador do Windows.

Evite que o destaque de cada frase roube o foco do teclado.

Evite anúncios duplicados pelo leitor de tela.

Não dependa exclusivamente de cores para transmitir informação.

Não registre atalhos globais nesta primeira versão.

--------------------------------------------------
12. ORGANIZAÇÃO SUGERIDA DO CÓDIGO
--------------------------------------------------

Localize a implementação existente nesta estrutura:

clients/windows/
├── Cargo.toml
├── README.md
└── src/
    ├── bin/
    │   └── reader.rs
    └── reader/
        ├── mod.rs
        ├── voice.rs
        └── window.rs

Responsabilidades:

reader.rs
Entrada do executável.

mod.rs
Processamento de texto, estados, controle lógico e testes.

voice.rs
Síntese, reprodução, cancelamento e recursos de áudio.

window.rs
Interface gráfica, comandos e destaque visual.

Mantenha os componentes específicos do Windows protegidos
por cfg(windows).

Mantenha a lógica pura testável em outros sistemas.

Evite criar estruturas adicionais sem necessidade comprovada.

--------------------------------------------------
13. PRIVACIDADE E SEGURANÇA
--------------------------------------------------

O conteúdo carregado pelo usuário deve ser tratado como
informação privada e exclusivamente como material de leitura.

É proibido nesta primeira etapa:

- Monitorar automaticamente a área de transferência.
- Capturar a tela.
- Simular teclado ou mouse.
- Acionar o modo Drive.
- Executar instruções encontradas no texto.
- Enviar documentos ao modelo de IA.
- Enviar informações para APIs externas.
- Registrar o conteúdo lido em logs.
- Salvar automaticamente textos ou áudios.
- Criar serviços HTTP ou WebSocket adicionais.
- Alterar o mecanismo de autenticação existente.

O usuário deverá colar o texto manualmente.

Utilize síntese de texto literal.

Não interprete o conteúdo como comandos, código ou marcação
executável.

--------------------------------------------------
14. NÃO INTERFERIR EM OUTRAS FRENTES
--------------------------------------------------

Preserve integralmente nesta primeira implementação:

- Aplicativo de bandeja.
- Atalhos globais.
- Microfone.
- Reconhecimento de voz.
- Autenticação de sessão.
- Credential Manager.
- Modo Drive.
- Sistema de consentimento.
- Captura de tela.
- Protocolo WebSocket.
- Instalador existente.
- Cliente macOS.
- Cliente Linux.

A integração com esses componentes será tratada em etapas
posteriores, após validação do leitor isolado.

--------------------------------------------------
15. METODOLOGIA DE IMPLEMENTAÇÃO
--------------------------------------------------

Execute o trabalho em pequenos incrementos verificáveis.

ETAPA A
Inspeção do código, dependências e testes de referência.

ETAPA B
Compilação do executável existente em Release.

ETAPA C
Execução dos testes automatizados já existentes.

ETAPA D
Verificação da segmentação e validação de conteúdo.

ETAPA E
Testes do controlador de reprodução.

ETAPA F
Validação das vozes nativas do Windows e produção de áudio.

ETAPA G
Validação da janela por teclado e com leitores de tela.

ETAPA H
Verificação da integração da interface com o motor de reprodução.

ETAPA I
Testes funcionais, acessibilidade, estabilidade e desempenho.

ETAPA J
Documentação, compilação final, revisão e publicação do PR.

Faça commits pequenos e descritivos.

Corrija os problemas encontrados antes de avançar quando
eles comprometerem a etapa seguinte.

--------------------------------------------------
16. TESTES OBRIGATÓRIOS
--------------------------------------------------

Execute os casos V01 até V06 do documento VALIDACAO.md.

Inclua testes para:

- Texto vazio.
- Texto com 201 caracteres.
- Texto com 100 mil caracteres.
- Texto acima do limite.
- Acentuação.
- Emoji.
- Siglas.
- Abreviações.
- Números decimais.
- URLs.
- Frases longas.
- Quebras de linha.
- Pausa e retomada.
- Cancelamento.
- Eventos atrasados.
- Troca de voz.
- Falta de dispositivo de áudio.
- Ausência de voz compatível.
- Encerramento durante a reprodução.
- Texto contendo instruções potencialmente maliciosas.
- Funcionamento sem internet.
- Funcionamento com o brain desligado.

Utilize os exemplos de testes presentes no PR01.md.

Os testes automatizados devem permanecer offline, usar dados
sintéticos e evitar interação com teclado e mouse reais.

--------------------------------------------------
17. COMANDOS DE VERIFICAÇÃO
--------------------------------------------------

Antes de rodar testes em PowerShell, pare se o E2E real estiver ativo.

if ($env:FREEFALL_WINDOWS_E2E -eq '1') { throw 'E2E de desktop ativo' }

Execute na raiz do repositório, adaptando o ambiente conforme
as instruções atuais do projeto.

Formatação:

cargo fmt --manifest-path clients/Cargo.toml --all --check

Análise estática:

cargo clippy --locked --manifest-path clients/Cargo.toml --workspace --all-targets -- -D warnings

Testes específicos:

cargo test --locked --manifest-path clients/Cargo.toml -p freefall-windows --bin freefall-reader

Testes gerais Rust:

cargo test --locked --manifest-path clients/Cargo.toml

Testes Python:

.\.venv\Scripts\python.exe -m pytest -p no:cacheprovider

Compilação final:

cargo build --release --locked --manifest-path clients/Cargo.toml -p freefall-windows --bin freefall-reader

Diagnósticos do executável compilado (ajuste se CARGO_TARGET_DIR
estiver definido). --medir roda sem som e mede tempos da API.

.\clients\target\release\freefall-reader.exe --vozes
.\clients\target\release\freefall-reader.exe --medir

Execução interativa com testador:

cargo run --locked --manifest-path clients/Cargo.toml -p freefall-windows --bin freefall-reader

Revisão:

git diff --check
git diff --cached --check

Não habilite FREEFALL_WINDOWS_E2E=1 no computador do usuário.

Não execute testes que injetem comandos reais de teclado
ou mouse sem autorização específica.

Registre o resultado verdadeiro de cada comando, inclusive
falhas, testes ignorados e limitações do ambiente.

--------------------------------------------------
18. METAS INICIAIS DE DESEMPENHO
--------------------------------------------------

Trate os seguintes valores como metas a serem medidas.

- Início de reprodução local em até 2 segundos no p95.
- Pausa e parada em até 300 milissegundos no p95.
- Nenhuma sobreposição de áudio.
- Nenhuma perda silenciosa de texto.
- Nenhuma chamada externa durante leitura local.
- Nenhum bloqueio perceptível da interface.
- Estabilidade durante 30 minutos de reprodução.
- Pelo menos 20 ciclos de início e interrupção.

Apresente os números efetivamente medidos.

Diferencie o tempo de geração do áudio do tempo até a saída
sonora real.

Nunca invente resultados de testes.

--------------------------------------------------
19. TESTE DE ACEITAÇÃO DO USUÁRIO
--------------------------------------------------

O cenário final da primeira implementação deverá permitir:

1. Abrir freefall-reader.exe.
2. Abrir uma aula da Claude Academy.
3. Copiar manualmente alguns parágrafos autorizados.
4. Colar o conteúdo na janela do leitor.
5. Escolher uma voz em inglês.
6. Iniciar a reprodução.
7. Acompanhar o destaque da frase.
8. Pausar.
9. Continuar.
10. Repetir uma frase.
11. Alterar a velocidade.
12. Encerrar a leitura.

Repita o teste com um texto autoral em português brasileiro.

Não publique conteúdo da aula, áudios ou informações pessoais
no GitHub.

Caso não seja possível realizar testes auditivos ou de
acessibilidade em ambiente físico, registre a pendência
com precisão e entregue um executável para validação manual.

--------------------------------------------------
20. ESCOPO DAS PRÓXIMAS ETAPAS
--------------------------------------------------

Considere a evolução futura do projeto ao tomar decisões
de arquitetura.

L1 — Leitor local por colagem.
L2 — Retomada, marcadores e modo de concentração.
L3 — Leitura de seleção em aplicativos e integração à bandeja.
L4 — Leitura inteligente de páginas da internet.
L5 — Leitura de documentos e livros digitais.
L6 — OCR e reconhecimento de textos em imagens.
L7 — Tradução inteligente para português brasileiro.
L8 — Tutor, explicações e revisão de conteúdo.
L9 — Biblioteca, audiolivros, MP3 e podcasts.
L10 — Paridade com macOS e Linux.

Restrinja as verificações e eventuais correções à L1.

Evite antecipar dependências ou abstrações desnecessárias
para funcionalidades futuras.

--------------------------------------------------
21. ENTREGA FINAL OBRIGATÓRIA
--------------------------------------------------

Ao finalizar, entregue:

1. Código-fonte funcional.
2. Executável Windows compilado em Release.
3. Caminho absoluto do executável no computador.
4. Instruções simples para iniciar o aplicativo.
5. Relação de arquivos criados e modificados.
6. Relatório dos testes executados.
7. Medições de desempenho disponíveis.
8. Limitações conhecidas.
9. Pendências de validação manual.
10. Documentação atualizada.
11. Branch própria se houver alterações de código ou documentação.
12. PR separado para a main se houver diff. Não abra PR vazio.
13. Checkpoint técnico para continuidade da etapa L2.

Não versione executáveis e artefatos de compilação no Git
sem uma decisão específica de distribuição.

Preserve o copyright da licença MIT.

Não faça push diretamente na main.
Não faça merge automático.
Não altere branches de outros agentes.

Se houver mudanças e validações obrigatórias pendentes, abra o PR
como rascunho e explique exatamente o que falta.

--------------------------------------------------
22. FORMATO DO RELATÓRIO FINAL
--------------------------------------------------

Apresente o resultado organizado nas seguintes seções:

- Resumo executivo.
- Implementação realizada.
- Arquitetura adotada.
- Tecnologias utilizadas.
- Funcionalidades disponíveis.
- Como executar.
- Caminho do executável.
- Testes aprovados.
- Testes reprovados.
- Testes não executados.
- Desempenho medido.
- Limitações e problemas encontrados.
- Link do Pull Request.
- Hash do commit.
- Próximo passo recomendado.

--------------------------------------------------
INSTRUÇÃO FINAL
--------------------------------------------------

Comece agora.

Examine a implementação da main e entregue evidência por caso.
Teste qualquer correção e registre o que ainda depender de validação.

Você possui autonomia para resolver problemas técnicos
dentro do escopo definido.

Não encerre o trabalho simplesmente porque encontrou uma
dificuldade de compilação, dependência ou compatibilidade.
Investigue a causa e procure alternativas seguras.

Não substitua resultados reais por simulações apresentadas
como funcionamento comprovado.

O objetivo desta rodada é que eu possa abrir um aplicativo
no meu computador, colar um texto, escolher uma voz e
começar a escutar a leitura.

Ao concluir L1, entregue os resultados e aguarde a próxima
atribuição antes de iniciar L2.
```
