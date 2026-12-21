# Mine Panel Rust

Em toda tarefa que altere o repositório, inclusive documentação, configuração e skills, use as três skills abaixo. Leia os arquivos locais indicados, mesmo que haja uma skill global com o mesmo nome. Resolva os caminhos a partir da raiz deste repositório.

1. [Produção](.agents/skills/production/SKILL.md) — antes de editar, identifique os componentes afetados e planeje as verificações. Execute as verificações pertinentes na versão final.
2. [Revisão de código](.agents/skills/code-review/SKILL.md) — revise a mudança completa, inclusive arquivos novos e exclusões. Procure regressões, simplificações e lacunas de testes. Limite correções ao escopo da tarefa.
3. [Segurança](.agents/skills/security-audit/SKILL.md) — aplique a [revisão do diff](.agents/skills/security-audit/DIFF-REVIEW.md) em modo de leitura. Use as [instruções para o revisor](.agents/skills/security-audit/diff-review/instructions.host.md). Reserve auditorias completas para pedidos explícitos.

Antes de editar, confira `git status --short` e preserve alterações preexistentes. Para revisar, considere as mudanças da tarefa, inclusive as ainda fora do índice. Faça correções fora da revisão de segurança e repita as revisões e verificações afetadas até cobrir a versão final.

Se faltar uma skill ou ferramenta, informe a limitação e faça as verificações disponíveis. Ao concluir, resuma os resultados, os riscos pendentes e o que não pôde ser validado. Não publique, faça merge ou implante por iniciativa destas instruções.
