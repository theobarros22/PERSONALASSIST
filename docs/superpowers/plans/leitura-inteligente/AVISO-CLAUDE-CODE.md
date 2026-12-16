<!-- Copyright (c) 2026 Freefall contributors | SPDX-License-Identifier: MIT -->
# Aviso de coordenação para o Claude Code

> **Documento histórico.** A L1 foi integrada pelo [PR #31](https://github.com/theobarros22/PERSONALASSIST/pull/31). Para continuar, use o [prompt atual do Claude Code](PROMPT-COMPLETO-CLAUDE-CODE-L1.md). As instruções de criação abaixo registram a tarefa original.

Claude, este é um aviso sobre uma nova frente do [PERSONALASSIST](https://github.com/theobarros22/PERSONALASSIST). Continue trabalhando na sua tarefa atual. Aguarde a atribuição explícita da implementação do leitor para evitar trabalho duplicado.

Estamos planejando o módulo **Leitura Inteligente**. A ideia é transformar textos em uma experiência de escuta que a pessoa controla. Queremos facilitar o estudo de quem tem dificuldade de manter a atenção, inclusive pessoas com TDAH, e oferecer uma experiência operável por teclado e compatível com tecnologias assistivas para pessoas cegas ou com baixa visão.

O exemplo que orienta o projeto é a [aula What is Claude?](https://academy.claude.com/courses/claude-101/what-is-claude). A pessoa quer ouvir a matéria enquanto acompanha o texto, repetir um parágrafo quando se distrair e retomar no dia seguinte. Em etapas posteriores, poderá ouvir a tradução em português brasileiro, pedir uma explicação e revisar o que aprendeu. A leitura fiel ficará sempre disponível e as adaptações serão identificadas.

**O Codex está cuidando do levantamento técnico, do [plano integrado](../2026-12-16-leitura-inteligente.md), da [divisão do primeiro PR](PR01.md) e dos [critérios de validação](VALIDACAO.md).** A implementação ficará com o agente designado para cada etapa, em branch separada.

A primeira entrega proposta é um leitor isolado no cliente Rust do Windows. O usuário cola o texto, escolhe uma voz local e pode ouvir, pausar, repetir, avançar, ajustar a velocidade e parar, com a frase destacada. Funciona sem internet ou brain e não envia o material para um modelo. A retomada persistente vem a seguir. Depois entram a leitura por seleção, páginas, arquivos, OCR, tradução, tutoria e biblioteca.

**O que precisamos de você agora** — Considere essa frente no planejamento. Não inicie a implementação do leitor com base neste aviso. Se estiver trabalhando na bandeja, atalhos, áudio, acessibilidade, captura privada ou empacotamento, sinalize pontos de sobreposição e indique os arquivos e PRs envolvidos. Preserve as interfaces existentes. A primeira entrega não exige mudar o handshake, o protocolo de sessão, o microfone ou o modo Drive.

Responda brevemente se há alguma interseção com sua tarefa atual e o que precisamos combinar antes da integração. Se não houver, siga normalmente.
