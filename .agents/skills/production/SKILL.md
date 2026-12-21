---
name: production
description: Verifique se uma alteração do Mine Panel Rust está pronta para produção. Use ao planejar e validar mudanças no Rust, painel web, SQLite, Docker, Coolify, CI, documentação ou skills do projeto.
---

# Validação de produção do Mine Panel Rust

Trabalhe na raiz do projeto. Compare o escopo da mudança com `.github/workflows/ci.yml`, `Dockerfile` e os comandos do projeto. Combine os grupos aplicáveis. Para mudanças apenas de texto ou instruções, valide os arquivos afetados sem exigir uma compilação da aplicação.

## Verificações comuns

- Examine `git status --short`, `git diff --check` e `git diff --cached --check`. Confira separadamente arquivos novos, exemplos de configuração e referências relativas. Não inclua dados locais, credenciais, chaves ou artefatos gerados.
- Reproduza o comportamento alterado com dados descartáveis. Quando houver mudança de contrato, confira também os consumidores, o caminho de erro, os testes e a documentação.

## Rust, dependências e painel web

No Windows, execute pelo wrapper que configura o compilador local. Em outros ambientes, substitua `.\dev.cmd` por `cargo`.

```powershell
.\dev.cmd fmt --all -- --check
.\dev.cmd clippy --all-targets --locked -- -D warnings
.\dev.cmd test --locked
.\dev.cmd build --release --locked
```

- O binário incorpora `web/` durante a compilação. Recompile antes de testar a interface. Para JavaScript alterado, rode `node --check` em cada arquivo e valide o fluxo no navegador. O site em `doc/` tem build separado.
- Para iniciar uma instância de teste, use `PANEL_DATA_DIR` temporário e vazio, uma porta livre em `PORT` e nenhuma `PANEL_PUBLIC_URL`. Abra `http://minepanel-<porta>.localhost:<porta>/`. Encerre a instância ao terminar. Não inicie jogos reais para testar a interface.
- Em mudanças de autenticação ou permissões, teste os acessos aceitos e recusados, a expiração ou revogação pertinente e a separação entre modo local e produção. Em mudanças de banco, teste a instalação vazia e a atualização de uma cópia descartável. Confira a estratégia de reversão em `DEPLOY.md`.

## Docker, Coolify e CI

Para alterações de empacotamento, implantação ou build, valide o Compose com `FRONTEND_URL=https://panel.example.org` no ambiente de teste. Confira também a imagem quando houver um daemon local disponível.

```sh
docker compose -f docker-compose.coolify.yml config --quiet
docker build --tag minepanel-rust:ci .
```

Revise as portas, volumes, permissões, variáveis e o healthcheck que a mudança afetar. A validação do Compose não comprova que a imagem foi construída ou que o serviço subiu. Verifique o contexto Docker antes de executar o build. Não use um daemon de produção.

## Documentação e skills

Confira os caminhos e comandos alterados. Para alterações no site VitePress, consulte `doc/AGENTS.md` e o script `docs:build` em `doc/package.json`. Para skills, valide o cabeçalho YAML, o nome da pasta, as referências e os recursos que a skill usa. Confira se o Git inclui os arquivos necessários.

Registre quais verificações passaram, falharam ou foram ignoradas. Distinga validação local, CI e implantação. Esta skill não autoriza deploy, publicação, migração de dados reais ou alterações em serviços externos.
