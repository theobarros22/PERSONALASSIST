<!-- Copyright (c) 2026 Freefall contributors | SPDX-License-Identifier: MIT -->
# Prompt do executor • Leitura Inteligente

> **Documento histórico.** A L1 foi integrada pelo [PR #31](https://github.com/theobarros22/PERSONALASSIST/pull/31). Para continuar, use o [prompt atual do Claude Code](PROMPT-COMPLETO-CLAUDE-CODE-L1.md). As instruções de criação abaixo registram a tarefa original.

Copie a mensagem abaixo para o agente que vai implementar.

---

Trabalhe no [PERSONALASSIST](https://github.com/theobarros22/PERSONALASSIST). Responda em português do Brasil. Implemente o primeiro incremento **L1 — Leitor local Windows**. Entregue código, testes, instruções de uso e PR separado. Limite esta rodada a L1.

Leia, nesta ordem, o [plano integrado](../2026-12-16-leitura-inteligente.md), o [roteiro do primeiro PR](PR01.md) e a [matriz de validação](VALIDACAO.md). Os três documentos estão em `docs/superpowers/plans/` e na subpasta `leitura-inteligente/`. Se ainda não estiverem na main, leia-os na branch `docs/intelligent-reading` pelo GitHub ou por `git show` a partir do commit de documentação fornecido. Mantenha o código baseado na main atual.

1. Confira instruções locais, `CONTRIBUTING.md`, licença MIT, CI, estado da árvore, SHA da main e PRs abertos. Preserve qualquer trabalho de terceiros. Em checkout limpo, crie `feat/reader-local-windows` a partir de `origin/main`. Sem push na main, alterações nos branches alheios ou merge automático.
2. Faça o teste de referência do cliente Windows. Adicione `freefall-reader` como binário isolado no pacote Rust `freefall-windows`. Comece pelos dois testes do roteiro e demonstre a falha antes da implementação. Valide a disponibilidade real da voz instalada e da reprodução interrompível no Windows desktop antes de ampliar a interface.
3. Entregue uma janela nativa operável por teclado para colar texto, escolher voz local em pt-BR ou inglês, ouvir, ajustar velocidade, pausar, continuar, repetir, avançar e parar, com destaque da frase atual. Mantenha texto e áudio em memória. O leitor deve funcionar com o brain desligado e sem internet. Voz não faz tradução.
4. Preserve bandeja, atalho de gravação, autenticação, protocolo, Drive, instalador e clientes das outras plataformas. Não injete teclado ou mouse, capture tela, monitore clipboard, envie conteúdo para serviços ou registre material do usuário. Sem OCR, tradução, tutor ou persistência neste PR. Preserve os avisos de copyright e MIT.
5. Execute V01–V06 e os comandos seguros da matriz. Use texto sintético nos testes. A [aula Claude 101](https://academy.claude.com/courses/claude-101/what-is-claude) é só para piloto manual autorizado por colagem. Não publique a aula, áudio ou capturas. Se faltar Windows físico, voz, leitor de tela ou testador, registre exatamente o que ficou pendente. Distinga testes simulados de audição real.
6. Revise o diff. Faça commits pequenos e publique um PR para `main` com SHA, arquivos, comando de abertura, resultados reais, limitações, como desativar e próximo teste pendente. Use rascunho se faltar validação obrigatória. Retorne o link e pare em L1. Não declare o módulo concluído com base apenas na compilação.
