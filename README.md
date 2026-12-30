# Mine Panel Rust

[Acessar o painel](https://panel.trajetoria.world/)

Painel web para administrar servidores de Minecraft Java e Bedrock. Um único binário Rust serve a interface e a API com Axum e Tokio. O painel usa SQLx com SQLite e mantém um projeto Docker Compose independente por servidor.

## Recursos

- Inicie, pare e reinicie servidores. Acompanhe o console e o uso de recursos no dashboard.
- Crie contas no painel e [defina permissões por servidor](#usuários-e-permissões-por-servidor).
- Gerencie jogadores, arquivos e mundos.
- Configure versões, plugins, mods e modpacks com integração ao Modrinth.
- Agende tarefas, crie backups e restaure dados.
- Proteja contas com autenticação em duas etapas por TOTP.

## Máquinas privadas (experimental)

Cada conta pode vincular um PC com um servidor Java Vanilla. O painel precisa estar publicado em HTTPS com a migração 0009. Atualize o agente junto com o painel para habilitar convites e limites. Antes de atualizar, faça uma cópia do banco com o painel parado. Para reverter, restaure a cópia junto com o binário anterior.

1. No PC, instale Python 3.10 ou superior. No Windows use Docker Desktop com contêineres Linux. No Linux use Docker Engine com o plugin Compose v2. Confira se `docker info` usa o daemon local e se `docker compose version` funciona. Reserve memória adicional para a JVM, Docker e sistema operacional.
2. Em **Configurações → Máquinas → Meu PC**, clique em **Gerar código**. Use somente sua própria conta. Quem controla essa conta decide quando o jogo inicia e qual versão roda no PC.
3. Copie [agent.py](agent.py) desta versão do projeto. Na pasta do arquivo, execute o comando correspondente, substituindo a origem pela exibida no site.

   **Windows**
   ```powershell
   py -3 agent.py --pair https://panel.trajetoria.world
   ```

   **Linux**
   ```sh
   python3 agent.py --pair https://panel.trajetoria.world
   ```

4. Leia a EULA, confirme se concordar e cole o código de uso único em até 10 minutos. Confirme o nome da conta proprietária no terminal antes de permitir o acesso. Se cancelar, desvincule no site antes de gerar outro código. Proteja o arquivo pessoal `~/.minepanel-agent/pair.json` como uma senha. Deixe o agente em execução. Nas próximas vezes omita `--pair` e o endereço.
5. Clique em **Atualizar estado**. Escolha versão numérica compatível com a imagem Java atual ou LATEST, memória de 1024 a 8192 MiB e 1 a 100 jogadores. Clique em **Salvar recursos** e depois em **Iniciar**. O agente consulta o painel aproximadamente a cada 10 segundos. O primeiro download pode demorar e aparecer como desconectado. Contêiner ativo não garante que o jogo terminou de carregar.

### Membros e convites

O PC começa privado. Em **Membros e convites**, informe o nome exato de uma conta ativa. Confira com a pessoa antes de convidá-la, pois o cadastro não verifica e-mail. O convite aparece em **Configurações → Máquinas** da conta indicada. Vale por 24 horas e pode ser aceito uma vez. O seletor permite alternar entre seu PC e os compartilhados.

- Sem opções marcadas, o convidado pode consultar estado, versão e recursos.
- **Iniciar e parar** permite controlar o funcionamento com a configuração salva.
- **Ajustar recursos** permite alterar CPU, memória e jogadores dentro dos limites. Isso pode reiniciar um servidor ligado.
- Somente o proprietário troca a versão, define os tetos, convida, edita permissões e desvincula o agente. Use **Editar** e envie o formulário novamente. Atualizar um convite pendente renova seu prazo.
- **Remover** cancela o convite ou revoga o acesso. O convidado pode recusar ou sair. Pedidos já salvos não são desfeitos. Desvincular o PC exclui todos os vínculos de membros.

Cada PC aceita até 20 membros e convites ativos somados. Cada conta pode receber até 100 vínculos ativos ou pendentes. O acesso ao painel é independente da entrada de jogadores no Minecraft.

### Limites do proprietário

O agente cria `~/.minepanel-agent/limits.json` no perfil local. Para ajustar os tetos, pare o servidor e o agente, edite o arquivo e inicie o agente novamente. Estes são os valores iniciais.

```json
{"memory":8192,"cpus":2,"players":100,"diskGiB":50}
```

Em **Limites da máquina**, o proprietário pode reduzir os valores de CPU (1–16), memória Java (1024–8192 MiB) e jogadores (1–100). Vale o menor teto entre painel e arquivo local. Reduzir limites no painel ajusta a configuração salva e pode reiniciar o jogo. Se reduzir os valores no arquivo, ajuste também a configuração no painel antes de iniciar. O agente recusa configurações acima dos tetos locais. O limite de memória do contêiner inclui 1024 MiB adicionais para a JVM. Para reservar 4096 MiB totais ao contêiner, defina `memory` como 3072.

O disco é monitorado localmente. A cada ciclo bem-sucedido com o jogo ativo, o agente mede `/data` com `du`. Ao atingir `diskGiB`, solicita parada e cria `~/.minepanel-agent/disk.blocked`. Libere espaço e remova esse marcador para permitir novo início. A medição não impõe uma cota rígida. O uso pode ultrapassar o teto entre ciclos ou se o agente ficar sem conexão. Imagens e logs do Docker ficam fora da medição.

### Rede e desligamento

Uma alteração concorrente impede salvar uma configuração desatualizada. Atualize o estado antes de tentar novamente. Iniciar ou parar preserva os recursos e a versão mais recentes. Consultas do agente em menos de dois segundos recebem a configuração sem gravar nova atividade.

O agente consulta o site por HTTPS e publica apenas a porta TCP 25565 do jogo em todas as interfaces do PC. Confira as regras de rede antes de iniciar. Acesso externo de jogadores depende da rede doméstica. O agente não configura o roteador. Se o painel ficar indisponível, o contêiner mantém seu estado. Pedidos pendentes podem ser aplicados na reconexão.

O mundo fica no volume Docker `<projeto>_world`. O agente exibe o nome do projeto ao iniciar. Faça backup antes de trocar versões e evite abrir mundos em versões anteriores. Console, arquivos, backups e mods do painel local ainda não estão integrados ao agente.

Para encerrar, escolha **Parar**, atualize até aparecer **Parado**, desvincule e encerre o agente com Ctrl+C. Revogar bloqueia novas consultas, mas não cancela ações em andamento nem remove o contêiner ou os dados. Se necessário, pare o contêiner pelo Docker local. Para um novo vínculo, guarde o arquivo de credenciais antigo em local privado fora da pasta do agente. Um novo vínculo cria outro volume.

Teste o agente sem iniciar jogos com `python -B -m unittest test_agent`.

## Instalação local

Instale o Git, o Rust estável com Cargo e um compilador C compatível com SQLite. Para iniciar jogos, instale o Docker com o plugin Compose.

```sh
git clone https://github.com/ratatta-na-nite/mine-panel-rust.git
cd mine-panel-rust
cargo run --release --locked
```

No Windows, também é possível executar `dev.cmd` no CMD ou `.\dev.cmd` no PowerShell, dentro da pasta do projeto. Sem argumentos, o script executa o mesmo comando do Cargo. Deixe o terminal aberto.

Para migrar uma instalação existente no Coolify, consulte o [guia de migração e reversão](DEPLOY.md) antes de trocar o serviço.

## Primeiro acesso

Abra [o painel local](http://minepanel-8092.localhost:8092/). No primeiro acesso, escolha um usuário sem @, informe seu e-mail e crie uma senha de pelo menos 8 caracteres. Clique em **Criar conta e entrar** para abrir o painel como administrador.

Faça o primeiro cadastro em uma máquina de confiança, antes de compartilhar o acesso. Enquanto o banco estiver vazio, outro usuário ou processo da mesma máquina também pode criar a primeira conta. Não exponha a porta local por proxy ou túnel. Em produção, o painel exige um administrador ativo já cadastrado e bloqueia o cadastro inicial.

Depois da configuração inicial, somente quem tem a permissão `manageUsers` pode criar contas em **Usuários**. As novas contas começam sem acesso aos servidores. O e-mail é opcional e não comprova identidade. O painel não oferece cadastro público.

Com `PANEL_PUBLIC_URL`, administradores precisam ativar a verificação em duas etapas. Após informar a senha, escolha **Configurar autenticador**, leia o QR Code, confirme a senha e o código e guarde o código de recuperação fora do painel. Ao usar a recuperação, configure o autenticador novamente para voltar a administrar. No modo local e para contas comuns, o segundo fator continua opcional.

Entre com usuário ou e-mail. No painel, abra **Segurança** para trocar a senha ou ativar a verificação em duas etapas. Leia o QR Code com um autenticador TOTP e confirme com sua senha e o código de seis dígitos. Guarde o código de recuperação fora do computador. Ele aparece uma única vez. Caso perca o autenticador, use esse código após digitar a senha. A recuperação encerra as sessões anteriores e desativa a verificação. Configure-a novamente. Cada código do autenticador vale para uma operação. Aguarde o próximo antes de confirmar outra.

Em outro CMD, teste as rotas públicas.

```bat
curl.exe --resolve minepanel-8092.localhost:8092:127.0.0.1 http://minepanel-8092.localhost:8092/health
curl.exe --resolve minepanel-8092.localhost:8092:127.0.0.1 http://minepanel-8092.localhost:8092/auth/setup-status
```

Use Ctrl+C para parar. A variável `PORT` troca a porta. O endereço fica restrito a `127.0.0.1`. Ajuste as duas ocorrências da porta em `http://minepanel-PORT.localhost:PORT/`. A página inicial em `localhost` ou `127.0.0.1` redireciona para esse endereço.

Quando disponível, `dev.cmd` usa o Rust GNU instalado em `.tools` com os componentes rustfmt, clippy e llvm-tools. O script restaura o ambiente ao terminar. Em outro computador sem essa pasta, ele usa o Cargo do sistema. A compilação do SQLite requer um compilador C compatível. Execute o binário na raiz do projeto, com a pasta `migrations` disponível.

## Navegação e modelos

Em **Início**, selecione um servidor para abrir a visão geral. Use **Gerenciar** para acessar arquivos, mundos, versões e jogadores conforme as permissões da conta. **Console** reúne comandos e registros. As URLs usam fragmentos como `#/servers/ilha/console` para preservar os endpoints JSON. Pressione **Ctrl+K** ou **/** fora de campos de texto para buscar páginas, servidores e ações. Em **Configurações** ficam a segurança da conta e a administração de usuários.

Em **Modelos**, filtre por edição ou categoria. **Criar agora** usa o nome, o identificador e a primeira porta sugerida que não conflita com os servidores cadastrados. O painel não verifica outros processos na máquina. **Personalizar** permite ajustar esses campos, a versão, a memória e o limite de jogadores. A edição e o tipo são fixos no modelo. Para escolher outro tipo, use **Novo servidor**. A criação retorna o endereço do servidor em `Location`. Paper otimizado ativa as flags Aikar, que podem ser alteradas nas configurações de recursos. Nenhum modelo inicia o jogo.

As duas rotas exigem `accessAllServers`. Consulte `GET /server-templates` para obter os modelos, propriedades e a imagem padrão. Envie `POST /server-templates/{id do modelo}` com `id` e `serverName`. Os campos opcionais são `minecraftVersion`, `port` (texto), `memoryMb`, `maxPlayers` e `java` (somente na edição Java).

## Primeiro servidor

1. Abra o Docker Desktop no modo de contêineres Linux. Confira `docker version` e `docker compose version` no CMD. O painel usa o Docker CLI e o Compose local. Não é preciso instalar Java no Windows.
2. Entre como administrador e clique em **Novo servidor**. Preencha nome, identificador, edição, tipo, versão, porta, memória e número de jogadores. O identificador aceita até 40 caracteres, com letras minúsculas sem acento, números e hífens.
3. Clique em **Salvar servidor**. Isso reserva as portas no painel e grava `data/servers/<id>/server.json`. É possível cadastrar sem o Docker iniciado.
4. Leia a [EULA do Minecraft](https://www.minecraft.net/eula). Se concordar, marque a caixa e clique em **Iniciar**. Só então o Compose baixa a imagem se ela estiver ausente e inicia o contêiner. A primeira instalação pode demorar. Acompanhe o console até o jogo estar pronto.
5. Use o endereço local exibido no painel. **Parar** e **Reiniciar** dão até 90 segundos para o contêiner encerrar. Fechar o painel ou usar Ctrl+C encerra a API e mantém os servidores independentes. Pare-os pelo painel antes de fechar o Docker Desktop.

| Edição | Configuração e conexão local |
| --- | --- |
| [Java](https://docker-minecraft-server.readthedocs.io/en/latest/configuration/server-properties/) | Imagem `itzg/minecraft-server` com Java selecionado pela versão. Vanilla, Paper, Fabric, Forge ou NeoForge. Porta sugerida 25565/TCP. O limite do contêiner soma 1 GiB à memória da JVM. RCON fica interno. |
| [Bedrock](https://github.com/itzg/docker-minecraft-bedrock-server#nethernet) | Imagem `itzg/minecraft-bedrock-server:latest`. Versão `LATEST` ou versão numérica a partir de 1.26.50, com transporte NetherNet. Com 10 jogadores na porta 19132/TCP, o painel reserva também 19133 a 19142/UDP. A memória limita o contêiner. |

O painel publica as portas em `127.0.0.1` por padrão. Para acesso Java na VPS, confira `JAVA_BINDINGS` no [guia do Coolify](DEPLOY.md). No Windows local, o destino é o mecanismo Linux do Docker Desktop. No Linux, o processo usa `/var/run/docker.sock`. O backend ignora contextos Docker remotos. O modo local pode abrir sem Docker. O modo público exige um daemon rootless disponível ao iniciar.

Antes de atualizar pelo Coolify, [prepare as permissões e confira os IDs no host](DEPLOY.md#preparar-o-docker-dedicado-antes-da-atualização). Confira o caminho literal do socket rootless no Compose e configure `PANEL_SOCKET_GID` para acessá-lo. Defina `PANEL_DATA_UID` e `PANEL_DATA_GID` para ler e gravar os dados do jogo.

### Editar um servidor

Entre como administrador, selecione o servidor e abra **Configurações** ao lado do nome. Revise a lista de campos alterados e escolha **Salvar alterações**. **Desfazer** restaura os valores de quando você abriu o editor.

| Seção | O que pode ser alterado |
| --- | --- |
| Geral | Nome, limite de jogadores, tempo de inatividade e mensagem da lista de servidores (MOTD) no Java. |
| Jogo | Modo de jogo e dificuldade. No Java, PvP, voo, blocos de comando e proteção do spawn. No Bedrock, cheats e exigência do pacote de texturas. |
| Recursos e rede | Memória, limite de CPU, porta e distância de visão. No Java, distância de simulação. No Bedrock, distância de ticks e máximo de threads. |

É possível salvar ajustes de jogo e recursos com o servidor ligado. Para aplicá-los, use **Parar** e depois **Iniciar**. **Reiniciar** reutiliza o contêiner atual. A opção **Manter no servidor** deixa a propriedade a cargo da imagem ou do arquivo em disco. Ela pode manter o último valor gravado pelo jogo.

Para mudar a porta, o Docker precisa estar conectado e o servidor parado ou ainda sem contêiner. No Bedrock, isso também vale para o limite de jogadores, pois cada vaga reserva uma porta UDP. O painel verifica conflitos com os demais servidores cadastrados. Portas Java publicadas por `JAVA_BINDINGS` ficam bloqueadas no editor.

O identificador, as permissões, os mundos e o modpack ativo são preservados. Para mudar o tipo ou a versão do Minecraft, use **Versão**. Se outro administrador salvar primeiro, recarregue a página e confira os valores antes de editar novamente.

A API recebe `PUT /servers/{id}` com todos os campos editáveis. Use o `configRevision` retornado por `GET /servers/{id}` e envie `serverName`, `port` (texto), `memoryMb`, `maxPlayers` e `game` (objeto). Inclua em `game` todos os ajustes opcionais que deseja manter sob controle do painel. Omissões removem essas substituições. Uma revisão desatualizada ou uma porta reservada resulta em HTTP 409.

### Bibliotecas de Forge e NeoForge

Em servidores Forge e NeoForge, inclusive modpacks, o painel monta um [volume local do Docker](https://docs.docker.com/engine/storage/volumes/) em `/data/libraries`. A gravação dos JARs de instalação acontece no sistema de arquivos Linux do Docker. O restante de `/data`, incluindo mundos, mods e configurações, permanece na pasta do perfil. Vanilla, Paper, Fabric e Bedrock mantêm a configuração anterior.

- Para aplicar a alteração a um servidor antigo, use **Parar** e depois **Iniciar**. O Compose recria o contêiner. **Reiniciar** reaproveita o contêiner atual.
- Na primeira preparação, um contêiner temporário sem rede copia a pasta local `libraries` para o volume, com a origem montada somente para leitura. O painel mantém a pasta original protegida em **Arquivos**. Mudanças posteriores na cópia local não são sincronizadas.
- O nome do volume é `mpr-<id>-<chave>-libraries-<perfil>`. O perfil é `base` ou o SHA-256 do arquivo de modpack. O painel valida o proprietário e o driver do volume. A troca de perfil e o arquivamento preservam o volume para reutilização. Para listar esses volumes, use `docker volume ls --filter label=io.minepanel.rust.libraries`.
- A cópia do diretório do servidor não inclui o volume Linux. Ao migrar a instalação para outro computador, pare o servidor e [faça backup do volume](https://docs.docker.com/engine/storage/volumes/#back-up-restore-or-migrate-data-volumes) além da pasta do perfil. Preserve o nome e a etiqueta `io.minepanel.rust.libraries` com a chave do servidor. Evite remover volumes de perfis inativos que ainda pretende usar.

### Dados, permissões e operação

O painel gera a especificação Compose em memória e envia pela entrada padrão do CLI. As imagens, montagens e ferramentas do console são fixas. Cada operação verifica o nome e a etiqueta de propriedade do contêiner. O marcador `active` indica que o diretório de dados do perfil atual existe. O estado do contêiner vem do Docker. O painel distingue a execução do contêiner da disponibilidade do jogo quando há verificação de saúde.

Os mundos ficam em `data/servers/<id>/mc-data`, montado em `/data`. Pare os servidores antes de copiar a pasta de dados. **Arquivar** exige confirmação e só funciona com servidor sem contêiner ou parado. Remove o contêiner parado, guarda toda a pasta em `data/servers/.archive-<id>-<chave>` e libera o identificador e as portas. Os acessos específicos ao ID são retirados. Ainda não existe restauração pela interface.

### Desempenho no dashboard

O painel atualiza estados e registros cinco segundos após cada ciclo. Em **Desempenho**, escolha 5 minutos, 1 hora ou 24 horas e passe o ponteiro pelo gráfico para comparar as quatro métricas no mesmo instante. As linhas tracejadas marcam os limites.

| Métrica | Como é medida | Alerta |
| --- | --- | --- |
| TPS | Variação de `time query gametime` dividida pelos segundos transcorridos em `/proc/uptime`. A primeira taxa exige duas leituras. | Abaixo de 18 |
| MSPT | Tempo médio por tick informado por `tick query`. | 50 ms ou mais |
| CPU | Uso do contêiner. 100% equivale a um núcleo lógico ocupado. | 100% ou mais |
| Memória | Uso em relação ao limite do contêiner, incluindo recursos fora do heap Java. | 90% ou mais |

O aviso local aparece após duas leituras consecutivas fora do limite e desaparece quando a condição deixa de ser confirmada. Uma lacuna longa, troca de contêiner ou dado ausente interrompe a sequência. Alertas não executam ações automáticas.

Enquanto o processo Rust estiver ativo, o painel coleta amostras a cada 15 segundos, mesmo sem o navegador. A coleta atende dois servidores por vez e pode levar mais tempo em instalações grandes. O SQLite guarda as últimas 24 horas por chave de servidor e perfil de modpack. A limpeza roda a cada dez minutos. As lacunas indicam períodos sem medições. A parada do servidor preserva o histórico.

No Java, os comandos de leitura usam o RCON interno. O console e os registros exigem, respectivamente, `useConsole` e `viewLogs` no servidor autorizado. A falta de suporte a um comando deixa a métrica correspondente indisponível. O painel não calcula TPS quando o relógio do jogo para de avançar. O Bedrock mostra apenas os recursos do Docker. Rede e disco são acumulados e o número de PIDs inclui threads.

O painel compartilha uma leitura contínua de `docker stats` entre os observadores do mesmo contêiner, com até oito contêineres em tempo real. A aba oculta desconecta o gráfico. A consulta periódica fornece uma alternativa se o fluxo cair. Quando o jogo estiver pronto, use o console para um comando por vez, como `list`. No Bedrock, a resposta aparece nos registros.

| Rota | Permissão |
| --- | --- |
| GET `/servers/{id}/metrics` | Fluxo SSE. Requer acesso ao servidor em execução. O painel revalida a sessão e as permissões durante a transmissão. |
| GET `/servers/{id}/metrics/history` | Exige acesso ao servidor. Retorna `now` e `points` em ordem cronológica. Cada ponto contém `at` em segundos Unix, `cpu` e `memory` em porcentagem, `tps` e `mspt`. Uma métrica indisponível vale `null`. |
| GET `/servers/all-status/{id}` | Estado de todos os servidores permitidos. Inclui métricas do selecionado em execução e registros para quem tem `viewLogs`. Com `?resources=false`, devolve `resources: null` sem esperar pelo Docker Stats. O painel usa essa opção enquanto recebe as métricas via SSE. |
| GET `/servers`, `/servers/{id}`, `/servers/all-status`, `/servers/{id}/status`, `/servers/{id}/resources` | Conta com acesso ao servidor. CPU e memória exigem contêiner em execução. |
| POST `/servers` | `accessAllServers`. Cadastra sem iniciar. |
| POST `/servers/{id}/start` | Administrador. O primeiro provisionamento exige `{"acceptEula":true}` após a concordância do operador. |
| POST `/servers/{id}/stop` e `/servers/{id}/restart` | Administrador. |
| GET `/servers/{id}/logs` | `viewLogs`. Até 100 linhas recentes, com limite de bytes. |
| POST `/servers/{id}/command` | `useConsole`. Corpo `{"command":"list"}`. |
| POST `/servers/{id}/archive` | Administrador. Confirme o identificador no corpo, por exemplo `{"confirm":"ilha"}`. |

Exemplo de corpo para cadastrar um servidor com `POST /servers` usando a sessão de administrador.

```json
{"id":"ilha","serverName":"Ilha","edition":"JAVA","serverType":"PAPER","minecraftVersion":"LATEST","port":"25565","memoryMb":2048,"maxPlayers":10}
```

### Console e atalhos

Com o servidor em execução, o console recebe por SSE as últimas 100 linhas sempre que a leitura do Docker muda. O painel consulta esse trecho a cada 1,5 segundo por fluxo, até oito fluxos simultâneos. A consulta periódica continua disponível se a transmissão cair. O console remove os códigos ANSI de cor antes de exibir, filtrar e baixar esse trecho. Em servidores muito ativos, linhas podem sair desse trecho entre leituras.

Use **Salvar** para guardar um filtro ou substituir outro de mesmo nome. Em **Comandos rápidos e atalhos**, prepare um comando, revise e use **Enviar**. As setas ↑ e ↓ percorrem os últimos 50 comandos enviados com sucesso nesta seleção de servidor. Esse histórico permanece na memória da página. Os atalhos salvos explicitamente ficam em texto no SQLite, por conta e servidor. Evite segredos.

- `GET /servers/{id}/logs/stream` exige `viewLogs`. Cada atualização revalida a sessão, o acesso e a identidade do servidor. Em `all-status/{id}`, use `logs=false` para omitir esse conteúdo durante a transmissão.
- `GET /servers/{id}/presets` lista os itens autorizados. Use POST na mesma rota com `kind` (`filter` ou `shortcut`), `name`, `value` e `level` opcional para filtros. Para excluir, envie `kind`, `name` e `remove: true`. Cada tipo admite até 30 itens. Filtros exigem `viewLogs` e atalhos exigem `useConsole`.

### Auditoria

Administradores acessam **Segurança → Auditoria**. O histórico registra respostas de login e ações autenticadas de escrita com horário, usuário identificado, rota, recurso, resultado HTTP e IP do par conectado (o proxy em instalações com proxy). A criação registra o ID devolvido em `Location` somente após o cadastro. Sair registra uma sessão válida efetivamente revogada. Consultas, tarefas internas, saídas sem sessão válida e a renovação de sessão ficam de fora. Falhas de login não atribuem uma identidade sem confirmação. O painel não copia senhas, comandos nem corpos das requisições para a auditoria.

Use `GET /audit-logs` com filtros exatos opcionais `actor`, `action`, `server`, `from` e `until` (segundos Unix, fim exclusivo). Cada página traz 50 eventos em ordem decrescente. Para avançar, envie o último ID em `before`. A retenção é de cerca de 100 mil eventos. O registro ocorre após a ação e pode faltar em caso de desconexão ou falha de gravação.

A migração 0007 cria tabelas de auditoria e preferências do console. Antes da atualização, faça uma cópia de `data/` com o painel parado. Em caso de reversão, restaure a versão anterior e a cópia correspondente do banco juntas.

## Versão, plugins e mods

Entre como administrador e pare o servidor. Na aba **Versão**, escolha o tipo e informe uma versão numérica ou `LATEST`. A opção de backup vem marcada e copia o mundo selecionado se ele já foi gerado. Para preservar também plugins e configurações, guarde uma cópia da pasta do servidor. Mudar de tipo pode alterar a organização das dimensões. Voltar a versões antigas pode danificar mapas.

**Aplicar no próximo início** grava a configuração sem iniciar o jogo. **Instalar e iniciar** também solicita a inicialização pelo Docker, respeitando a confirmação da EULA. O Compose pode recriar o contêiner parado para aplicar a versão, inclusive na primeira inicialização de contêineres anteriores à identificação de versão. A montagem de dados, as portas, os acessos e a agenda são preservados. A imagem baixa o software na inicialização. A escolha de uma versão numérica não garante sua disponibilidade. Confira o console para confirmar a instalação.

Por padrão, o painel seleciona uma [imagem da JVM](https://docker-minecraft-server.readthedocs.io/en/latest/versions/java/) conforme a versão informada. Cada tipo pode exigir sua própria combinação de Java e Minecraft. No [Bedrock](https://github.com/itzg/docker-minecraft-bedrock-server#nethernet), use o número completo do servidor compatível com NetherNet ou `LATEST`.

Na criação e em **Versão**, escolha Java automático, 17, 21 ou 25 por servidor. Fabric, Forge e NeoForge aceitam uma versão opcional do carregador, como `0.19.5` no Fabric. Um modpack ativo controla o Minecraft e o carregador. Você ainda pode trocar o Java e as flags da JVM, que valem para todos os perfis desse servidor.

A API de criação e de versão aceita `"java":{"version":25,"loaderVersion":"0.19.5","jvmFlags":"-XX:+UseG1GC -XX:MaxGCPauseMillis=200"}`. Use `null` em `version` para seleção automática e strings vazias para remover os demais ajustes. Em **Versão**, envie o `configRevision` atual, obrigatório para perfis com versões controladas pelo pacote. Deixe `loaderVersion` vazio nesses perfis.

Separe as flags por espaço, até 512 caracteres. O painel permite `-XX:+` com UseG1GC, UseZGC, UseParallelGC, AlwaysPreTouch, DisableExplicitGC, UseStringDeduplication, ParallelRefProcEnabled, PerfDisableSharedMem e ExitOnOutOfMemoryError. Escolha um só coletor. Com as flags Aikar ativadas, o painel aceita apenas G1GC. Aceita também `-XX:Nome=valor` para MaxGCPauseMillis, ActiveProcessorCount, ParallelGCThreads, ConcGCThreads, InitiatingHeapOccupancyPercent e G1ReservePercent, além de `-Dfml.readTimeout=valor`, `-Dfile.encoding=UTF-8` e `-Djava.awt.headless=true`. Ajuste a memória em **Configurações**.

| Tipo Java | Arquivos reconhecidos em **Plugins e mods** |
| --- | --- |
| Vanilla | Sem carregador de JARs adicionais. |
| [Paper](https://docker-minecraft-server.readthedocs.io/en/latest/types-and-platforms/server-types/paper/) | Plugins com `plugin.yml` ou `paper-plugin.yml`. |
| [Fabric](https://docker-minecraft-server.readthedocs.io/en/latest/types-and-platforms/server-types/fabric/) | Mods com `fabric.mod.json`. |
| [Forge ou NeoForge](https://docker-minecraft-server.readthedocs.io/en/latest/types-and-platforms/server-types/forge/) | Mods com descritores em `META-INF` ou `mcmod.info` no Forge antigo. |

O envio aceita JARs locais de até 64 MiB. **Desabilitar** adiciona o sufixo `.disabled`. **Habilitar** confere o descritor novamente. **Arquivar** guarda o JAR fora de `mc-data` e preserva as configurações. Para trocar um JAR de mesmo nome, arquive o anterior antes do envio. Desabilite mods incompatíveis antes de trocar de carregador. Instale apenas arquivos de confiança. No envio de um JAR local, o painel verifica a presença do descritor. Confira a origem e instale manualmente as dependências desse arquivo. A compatibilidade final aparece quando o jogo carrega os arquivos. Os pacotes Bedrock não são JARs.

## Catálogo Modrinth e modpacks

No servidor Java, entre como administrador e abra **Modrinth**. O painel envia a pesquisa e os filtros à [API de busca](https://docs.modrinth.com/api/operations/searchprojects/) e consulta as [versões do projeto](https://docs.modrinth.com/api/operations/getprojectversions/). A busca considera os projetos marcados como obrigatórios ou opcionais para servidor.

- **Plugins e mods** ficam disponíveis conforme o carregador. Paper aceita projetos Paper, Spigot e Bukkit. Fabric, Forge e NeoForge usam seu respectivo filtro. Com `LATEST` é possível pesquisar. Para instalar, escolha uma versão numérica de Minecraft na aba **Versão** e pare o servidor. Ao instalar um mod, o painel inclui as dependências obrigatórias declaradas pelo projeto no Modrinth. Para plugins, instale as dependências separadamente. O painel confere o tamanho, o SHA-512 e o descritor antes de publicar o JAR.
- **Modpacks** estão disponíveis inclusive em Vanilla e Paper. Adicione uma versão à biblioteca ou importe um [arquivo .mrpack](https://support.modrinth.com/en/articles/8802351-modrinth-modpack-format-mrpack) local de até 2 GiB. O manifesto precisa especificar Minecraft Java com versão numérica e um carregador Fabric, Forge ou NeoForge. A validação limita os caminhos e as fontes de download. Use apenas pacotes confiáveis, pois o conteúdo poderá executar código no contêiner.
- Pare o servidor e clique em **Ativar**. O painel usa a versão do pacote e monta o arquivo somente para leitura. No próximo início, o [instalador Modrinth da imagem itzg](https://docker-minecraft-server.readthedocs.io/en/latest/types-and-platforms/mod-platforms/modrinth-modpacks/) instala os arquivos do servidor e o carregador. Confira o console e o consumo de memória. Um pacote pode exigir mais recursos ou conter mods incompatíveis.
- **Ative o perfil antes de importar seu mundo**. Em **Mundos**, importe o mapa e selecione-o para o próximo início. Se já importou em outro perfil, exporte o mundo desse perfil primeiro.
- Para excluir um mod instalado pelo pacote, pare o servidor e desabilite ou arquive o JAR em **Plugins e mods**. Arquivar um JAR diretamente em **Arquivos → mods** também o exclui. Ao iniciar, o painel envia ao [instalador Modrinth](https://docker-minecraft-server.readthedocs.io/en/latest/types-and-platforms/mod-platforms/modrinth-modpacks/) os nomes dos JARs desabilitados e arquivados nesse perfil. Use **Habilitar** ou **Restaurar e habilitar** para desfazer. Se instalar outro JAR de mesmo nome, arquive o substituto para restaurar o original. O substituto fica na lixeira do servidor. Revise as dependências antes de iniciar.
- Cada arquivo tem perfil próprio, identificado pelo SHA-256, com dados em `pack-<hash>-mc-data`, seleção de mundo e backups independentes. Contas do painel, portas e tarefas continuam associadas ao servidor. Revise os agendamentos antes da troca. Para voltar aos dados e à versão originais, pare e **Desative** o pacote. **Arquivar** retira o arquivo inativo da biblioteca e mantém seus dados. Importar o mesmo arquivo recupera o perfil.

### Instalação automática de mods

Em **Modrinth**, escolha **Mods**, busque um projeto, abra **Versões** e confirme em **Instalar JAR**. O resultado separa os arquivos instalados agora dos já encontrados no perfil. Por exemplo, para Fabric 1.21.4, a instalação do Tree Harvester 9.1 também traz o Collective.

- O Rust percorre as dependências `required` declaradas nos [dados de cada versão](https://docs.modrinth.com/api/operations/getversion/), inclusive as indiretas. Ignora as opcionais e as já incorporadas ao JAR. Dependências ausentes nos metadados podem exigir instalação manual.
- O painel respeita versões fixadas. Nos demais casos, reutiliza uma versão compatível identificada pelo SHA-512 ou escolhe uma versão compatível com preferência por estável, depois beta e alfa. O cálculo dos hashes é local. Não envia arquivos do servidor ao Modrinth.
- Cada operação admite até 32 projetos e 256 MiB no total, com 64 MiB por JAR. Em caso de versões exigidas conflitantes, arquivo desabilitado reconhecido ou destino ocupado, confira **Plugins e mods**. O painel não substitui arquivos nem reativa mods desabilitados.
- Os downloads vão para arquivos temporários. Após validar os JARs e confirmar novamente a parada do servidor, o painel publica os arquivos e tenta desfazer as inclusões do lote se ocorrer uma falha de gravação. A instalação de mods avulsos é independente do instalador de pacotes `.mrpack`.

| Rotas de administrador em `/servers/{id}` | Uso |
| --- | --- |
| GET `/modrinth?kind=mod&q=lithium&offset=0` | Busca paginada de `mod`, `plugin` ou `modpack`. Use `project` com o ID do projeto para obter até 100 versões. |
| POST `/modrinth` | Envie `{"kind":"mod","version":"ID"}` com o ID da versão. Para mods, a resposta inclui as listas de nomes `installed` e `reused`. Pacotes entram na biblioteca sem ativação automática. |
| GET ou PUT `/modpacks` | Lista a biblioteca ou recebe os bytes de um arquivo. |
| POST `/modpacks` | Envie `{"id":"SHA256","action":"activate"}`. Também aceita `deactivate` e `archive`. |

## Jogadores

Abra **Jogadores** e clique em **Atualizar**. A aba combina dados locais e a resposta ao comando `list` quando o jogo está em execução. Selecione um nome ou digite-o, escolha a ação e confirme. Há ações para expulsar, conceder ou retirar operador e gerenciar a lista de acesso. No Java também é possível banir, desbanir e ligar ou desligar a lista de acesso.

No Bedrock, o painel associa as permissões aos nomes conhecidos em `allowlist.json`. A imagem [envia as respostas ao log](https://github.com/itzg/docker-minecraft-bedrock-server#executing-server-commands). Se o servidor responder lentamente ou em outro formato, confira o console. A administração de jogadores do Minecraft é independente das contas do painel.

### API de administração do jogo

As rotas usam o prefixo `/servers/{id}` e exigem administrador, exceto `/version`, que permite `changeServerVersion` em um servidor autorizado.

| Rota | Operação |
| --- | --- |
| POST `/version` | Envie `serverType`, `minecraftVersion`, `backup` e `confirm` igual ao ID do servidor. Para ajustar a JVM ou o carregador, inclua `java` e `configRevision`. A inicialização continua em `POST /start`. |
| GET ou PUT `/extensions` | Lista os JARs ou recebe seus bytes com `?kind=plugin&name=exemplo.jar` ou `kind=mod`. |
| POST `/extensions` | Envie `action` como `toggle`, `archive` ou `restore` (mod arquivado no perfil ativo), com `kind`, `name` e o valor atual de `enabled`. Para arquivar, inclua `confirm` igual ao nome do arquivo. |
| GET `/players` | Lista nomes, permissões e avisos de leitura dos arquivos locais. |
| POST `/players` | Envie `action` como `list`, `kick`, `op`, `deop`, `allow`, `remove`, `ban`, `pardon`, `whitelistOn` ou `whitelistOff`. Para ações individuais inclua `name`. |

## Arquivos e mundos

Entre como administrador, escolha o servidor e abra **Arquivos** ou **Mundos**. O painel usa a pasta `mc-data` daquele servidor. Com o jogo em execução ou o Docker indisponível, a consulta e o download individual continuam disponíveis. Pare o servidor pelo painel antes de alterar dados ou exportar um mundo. Evite alterar as pastas por outro programa ou iniciar o contêiner externamente durante as operações.

### Arquivos

- Clique nos segmentos do caminho para navegar. Use o botão direito ou **•••** para renomear, arquivar ou executar operações em um item. Clique no nome de um arquivo para editar texto UTF-8 de até 1 MiB. Se o conteúdo mudar em outra aba, a gravação é recusada. Copie suas alterações e reabra o arquivo para compará-las.
- O gerenciador bloqueia links, caminhos externos e alterações diretas na EULA e nos mundos reconhecidos. Use somente arquivos de origem confiável. Plugins e outros executáveis podem rodar no contêiner durante a inicialização.
- **Arquivar** move o item para `data/servers/<id>/.trash-*`, fora da montagem. Para restaurar, pare o servidor e o painel e mova o item de volta ao local original sem substituir dados existentes.

- Arraste arquivos e pastas para a área de envio ou use **Enviar pasta**. Cada ZIP pode ter até 1 GiB e os demais arquivos até 64 MiB. A seleção aceita até 10 mil arquivos e ignora pastas vazias. O envio cria as pastas necessárias e exige nomes livres. Se houver um erro ou cancelamento, os arquivos já concluídos permanecem no destino.
- Selecione até 100 itens da mesma pasta para mover, copiar ou compactar. Use caminhos relativos a `mc-data`, com `/`. Informe uma pasta existente ou deixe em branco para usar a raiz. Para compactar, inclua o nome do novo ZIP. **Extrair ZIP** cria uma pasta para cada ZIP selecionado. Nenhuma operação substitui destinos existentes.
- As operações em lote exigem leitura e escrita, servidor parado e até 10 mil itens e 1 GiB por etapa. A contagem inclui subpastas. Para importar mapas, use **Mundos**.

### Envios retomáveis

Arquivos, mundos, modpacks, JARs e complementos usam blocos de até 4 MiB. Clique em **Pausar** e depois em **Retomar**, inclusive após uma falha de rede durante a transferência. Mantenha a página aberta. A sessão expira após 30 minutos sem gravar blocos ou ao reiniciar o painel. Há no máximo três envios pendentes por conta e 16 no painel. O destino só recebe o arquivo após a validação final.

Se a finalização falhar temporariamente, clique em **Tentar novamente**. Só essa ação consulta o resultado e repete a finalização se ainda for necessária, sem retransmitir o arquivo. O painel guarda os últimos 256 recibos em memória, válidos por até 30 minutos e vinculados à conta e ao perfil. Se a sessão e o recibo estiverem indisponíveis, confira o destino antes de iniciar outro envio.

### Complementos Bedrock

Como administrador, abra **Complementos Bedrock**. Pare o servidor para importar um `.mcpack`, `.mcaddon` ou `.zip` de fonte confiável. Os pacotes podem incluir scripts. O painel lê o `manifest.json` e instala comportamentos e recursos em `behavior_packs` e `resource_packs`. Aceita até 64 MiB por envio, 256 MiB extraídos, 10 mil entradas e 64 pacotes por importação, com um nível de arquivos aninhados. UUIDs duplicados são recusados.

Gere ou importe o mundo e selecione-o em **Mundos**. Busque o pacote pelo nome ou UUID, ative-o e ajuste a posição com **Subir** ou **Descer**. A ordem é independente por tipo e mundo. O painel preserva as referências externas em `world_behavior_packs.json` e `world_resource_packs.json`. Quando um pacote ausente já é referenciado, a importação exige o mesmo UUID, tipo e versão em todos os mundos afetados. Confira a lista de mundos antes de confirmar a reinstalação. Isso pode habilitar scripts no próximo início. Uma mudança no arquivo ou nas referências afetadas invalida a confirmação. Reinicie o jogo para aplicar. Para remover, desative o pacote em todos os mundos e use **Arquivar**. A pasta permanece em disco, fora do jogo.

### Mundos

- **Novo mundo** escolhe um nome livre para geração pelo Minecraft no próximo início. O mapa anterior continua no disco. Use até 64 bytes em letras, números, espaços, hífens e sublinhados.
- **Importar mundo** aceita um ZIP ou `.mcworld` com `level.dat` na raiz ou dentro de uma única pasta. O Bedrock precisa da pasta `db`. O painel confere a estrutura, sem converter edições nem validar o conteúdo interno do jogo. Use mapas compatíveis com a versão escolhida.
- **Selecionar** grava `world.txt` ao lado de `server.json`. Essa escolha prevalece sobre `level-name` de `server.properties`. No próximo início, o Compose pode recriar o contêiner parado para aplicar [LEVEL no Java](https://docker-minecraft-server.readthedocs.io/en/latest/configuration/server-properties/#level-world-save-name) ou [LEVEL_NAME no Bedrock](https://github.com/itzg/docker-minecraft-bedrock-server#server-properties). A pasta de dados permanece montada.
- **Exportar** cria um pacote com o mundo. No Paper, se houver pastas irmãs `_nether` e `_the_end`, elas acompanham o mapa na exportação, na importação para outro Paper e no arquivamento. Selecione outro mundo antes de arquivar o atual.
- Cada pacote admite até 2 GiB compactados, 4 GiB extraídos e 50 mil entradas. Reserve espaço temporário em disco. A exportação de mundo não inclui plugins nem substitui uma cópia completa dos dados do servidor.

### API de armazenamento

As rotas abaixo usam o prefixo `/servers/{id}`. Em servidores autorizados, a leitura de arquivos exige `viewServerFiles` e a escrita exige `useServerFiles`. Mundos exigem administrador. Os caminhos são relativos a `mc-data`, separados por `/` e codificados na URL. Os pedidos PUT recebem os bytes diretamente.

| Rota | Operação |
| --- | --- |
| GET `/files?path=` | Lista a raiz ou uma pasta, com indicação de proteção. |
| POST `/files` | Envie `action` e `path`. Use `mkdir`, `rename` com `name` ou `trash` com `confirm` igual a `path`. |
| GET ou PUT `/files/content?path=arquivo.txt` | Baixa ou cria um arquivo. Para editar, acrescente `&revision=read` ao GET e devolva o hash recebido em `&revision=<hash>` no PUT. |
| POST `/files/batch` | Envie `action` (`move`, `copy`, `compress` ou `extract`), `paths` (lista de caminhos) e `destination` (pasta ou caminho do ZIP). |
| POST `/uploads` | Inicie com `{"action":"start","kind":"file","name":"config/a.txt","size":20}`. Retorna `id` e `offset` em bytes. Para consultar, concluir ou descartar, envie o mesmo `id` com `action` igual a `status`, `finish` ou `cancel`. |
| PUT `/uploads?id=...&offset=...` | Envie o bloco a partir da posição confirmada. A resposta traz a próxima posição. Se perder a resposta, consulte `status` antes de reenviar. |
| GET `/addons?q=...` | Lista os pacotes e a ordem no mundo selecionado. Filtro opcional por nome ou UUID. Exige administrador e Bedrock. |
| PUT `/addons?name=arquivo.mcaddon` | Importa os pacotes sem alterar a lista de ativação dos mundos. |
| POST `/addons` | Envie `world`, `kind` (`behavior` ou `resource`), `id` (UUID) e `action` (`enable`, `disable`, `up`, `down` ou `archive`). |
| GET ou POST `/worlds` | Lista mundos ou recebe `action` e `name`. Use `create`, `select` ou `archive` com `confirm` igual a `name`. |
| GET ou PUT `/worlds/zip?name=Ilha` | Exporta ou importa um pacote. A importação exige destino livre. |

Em `/uploads`, use `kind` igual a `file` para um caminho relativo com a permissão `useServerFiles`. Os tipos `world`, `modpack`, `plugin`, `mod` e `addon` exigem administrador. Em `name`, informe o nome do mundo de destino ou o nome do arquivo com extensão para os demais tipos. A sessão fica vinculada à conta e ao perfil do servidor. Se a resposta de `finish` se perder, consulte `status` com o mesmo ID. Quando `finished` for `true`, a publicação já ocorreu. Um erro 404 sem recibo não comprova que ela falhou.

Quando a reinstalação de um complemento requer confirmação, a API retorna HTTP 409 com `worlds` e `confirmation`. Após a aprovação, repita `finish` com o mesmo ID e o campo `confirmation` recebido. O envio direto por PUT exige repetir o mesmo arquivo com `&confirmation=...` na URL. O painel revalida os mundos e o arquivo antes da instalação.

## Backups e restauração

Como administrador, selecione o servidor e abra **Backups**. Para uma cópia manual, pare o jogo, escolha um mundo já gerado e clique em **Criar backup**. O painel grava um ZIP em `data/servers/<id>/backups/`, fora da montagem do jogo. Para manter uma cópia em outro dispositivo, use **Baixar**. O botão **Arquivar** move uma cópia para uma pasta `.trash-*` do servidor.

Para recuperar um mapa, pare o servidor, clique em **Restaurar**, escolha um nome livre e confirme em **Restaurar cópia**. Marque a opção de seleção para usar a cópia no próximo início. Para voltar ao mapa anterior, escolha-o em **Mundos**. O painel verifica o SHA-256 antes de baixar ou restaurar e recusa um destino existente. Não renomeie manualmente os pacotes na pasta de backups. Para recuperar um ZIP externo, use **Mundos** e **Importar mundo**.

Valem os mesmos limites da exportação de mundos, incluindo as dimensões do Paper. Os backups cobrem os dados do mundo. Configurações do servidor, plugins, contas e agenda exigem uma cópia separada da pasta de dados. Mantenha uma cópia em outro disco para se proteger de falhas no armazenamento local.

## Tarefas automáticas

1. Abra **Tarefas** e escolha **Nova tarefa**. Selecione backup, iniciar, parar ou reiniciar.
2. Informe a primeira execução no horário local do navegador. Para executar uma vez, use 0 minutos. Para repetir a cada seis horas, use 360. Os intervalos são fixos em minutos.
3. Para backups, escolha quantas cópias guardar por tarefa e por mundo. O formulário sugere 7. Zero mantém todas. A retenção exclui as mais antigas após salvar uma cópia nova e não afeta backups manuais ou de outras tarefas.
4. Clique em **Salvar e ativar**. Use a lista para editar, pausar, retomar, excluir e consultar o resultado mais recente. A edição reativa a tarefa. Excluir uma tarefa preserva seus backups.

O backup automático usa o mundo selecionado no momento da execução. Por padrão, o servidor precisa estar parado. A opção **Autorizar parada temporária** permite desconectar os jogadores, parar o contêiner em execução e tentar religar o mesmo contêiner depois, inclusive em caso de falha na cópia. Um servidor que já estava parado permanece parado. O primeiro provisionamento exige confirmação manual da EULA.

O processo Rust deve estar em execução. Pode fechar o navegador. O agendador consulta o SQLite a cada cinco segundos e executa até quatro tarefas simultâneas, uma por servidor. O painel adia tarefas quando outra operação ocupa o servidor. Com mais de um minuto de atraso, ações de energia e backups que autorizam parada são pulados. Backups sem parada podem recuperar uma execução atrasada. Os intervalos perdidos não geram uma sequência de execuções.

Use Ctrl+C e aguarde as tarefas em andamento. Uma interrupção forçada pode deixar o servidor parado. No próximo início, as tarefas interrompidas ficam pausadas com aviso para conferir o servidor. A agenda persiste no SQLite e pertence à instância do servidor. Arquivar o servidor remove suas tarefas e mantém os backups na pasta arquivada. Use somente um processo por pasta de dados.

### API de manutenção

Rotas de administrador com o prefixo `/servers/{id}`. Use os identificadores retornados pelas listagens. A agenda usa segundos Unix e o campo `createdAt` dos backups usa milissegundos Unix.

| Rota | Operação |
| --- | --- |
| GET `/backups` | Lista cópias, tamanho, data, mundo, hash e tarefa de origem. |
| GET `/backups/zip?id=...` | Baixa o pacote verificado. Codifique o ID na URL. |
| POST `/backups` | Envie `{"action":"create","world":"world"}`, `{"action":"restore","id":"...","name":"Copia","select":true}` ou `{"action":"archive","id":"...","confirm":"..."}`. |
| GET `/schedules` | Lista tarefas, horários e resultado mais recente. |
| POST `/schedules` | Use `action` igual a `save` com `kind` (`backup`, `start`, `stop` ou `restart`), `at` e `minutes`. Para backup, informe `keep` e `stopForBackup`. Inclua `id` para editar. Use `toggle` com `id` e `enabled` para pausar ou retomar, ou `delete` com `id` para excluir. |

## Usuários e permissões por servidor

Abra **Usuários** na barra do painel. As contas desta tela dão acesso ao Mine Panel. A lista de jogadores do Minecraft fica em **Jogadores**.

1. Clique em **Novo usuário**. Informe usuário e senha de pelo menos 8 caracteres. O e-mail é opcional. A conta é criada sem servidores liberados.
2. Como administrador, abra **Acessos** e marque os servidores que a pessoa pode ver. Só marcar um servidor libera a consulta ao estado e às métricas quando não há permissões padrão.
3. Em **Permissões padrão**, escolha o que a pessoa pode fazer nos servidores liberados. Para usar uma lista diferente em um deles, marque **Personalizar** nesse servidor. A lista personalizada substitui a padrão, inclusive quando vazia.
4. Clique em **Salvar acessos**. A API verifica as permissões a cada requisição. Se o usuário já estiver conectado, recarregue o painel dele para atualizar os controles.

Por exemplo, para liberar a leitura de logs em dois servidores e o envio de comandos apenas em **Ilha**, marque **Ver logs** no padrão, libere ambos e personalize **Ilha** com **Ver logs** e **Enviar comandos**.

- **Acessar todos** inclui servidores futuros e permite criar servidores. Para liberar somente os atuais, marque cada um separadamente.
- **Listar e criar usuários** permite consultar as contas e cadastrar usuários comuns. Somente administradores alteram os acessos de contas comuns. As contas de administrador ficam protegidas nesta tela.
- Desmarcar **Conta ativa** e salvar encerra todas as sessões da conta. Reativá-la exige novo login. Remover o acesso a um servidor descarta sua personalização.
- A migração SQLite `0006` mantém os acessos e permissões anteriores como padrão. Antes de atualizar, guarde uma cópia de `data/` com o painel parado. Para reverter, restaure o binário e o banco anteriores juntos, pois versões anteriores não aplicam restrições por servidor.

## Banco e sessões

O primeiro início local cria `data/minepanel-rust.sqlite3` e aplica as migrações de `migrations/`. A variável `PANEL_DATA_DIR` permite separar bancos de teste. Mantenha a pasta privada, pois ela contém usuários, hashes de senha, sessões e a chave aleatória de assinatura. Para fazer uma cópia local, pare o serviço e copie a pasta inteira, incluindo arquivos WAL existentes. Para converter uma cópia do NestJS, use o [importador offline](DEPLOY.md).

As senhas usam Argon2id. O mínimo de 8 caracteres vale para senhas novas. O JWT HS256 dura até 15 minutos. A sessão termina oito horas após o login, mesmo com renovações. Cada renovação substitui o token anterior, armazenado apenas como hash SHA-256. O logout revoga a sessão atual. Desativar um usuário revoga todas as sessões dele. As verificações de senha e os cadastros compartilham um limite local de 10 operações por minuto. A renovação aceita 20 por minuto.

Os cookies `mp_rust_access` e `mp_rust_refresh` usam HttpOnly e SameSite Strict, restritos ao nome do painel. Cookies são compartilhados entre portas no mesmo nome de host. Não use esse nome para outros serviços. Mantenha o modo HTTP local restrito ao computador. Em produção, `PANEL_PUBLIC_URL` ativa as validações de HTTPS e os cookies com prefixo `__Host-` e atributo Secure. As sessões do NestJS não são reutilizadas.

Os segredos TOTP são cifrados com XChaCha20-Poly1305. Preserve o arquivo `totp.key` junto com o banco nas cópias de segurança e limite o acesso à pasta de dados. Quem tiver ambos poderá recuperar os segredos. O código de recuperação serve apenas para o segundo fator. Não há redefinição de senha por e-mail.

| Método e rota | Acesso e comportamento |
| --- | --- |
| GET `/auth/setup-status` | Público. Informa se a instalação precisa de administrador. |
| POST `/auth/setup-admin` | Apenas no modo local, com `Origin` do painel e banco sem usuários. Recebe `username`, `email` e `password`. Cria o administrador uma vez e abre sessão. |
| POST `/auth/login` | Aceita `username` com nome ou e-mail e `password`. Em caso de HTTP 428, repita com `code` do autenticador ou de recuperação. |
| GET `/auth/security` | Retorna se o segundo fator está ativo (`enabled`) e se é obrigatório (`required`). |
| POST `/auth/security/enroll` | Gera uma chave provisória e o QR Code localmente. A ativação expira em 10 minutos. |
| POST `/auth/security` | Exige `password` e `action` (`enable`, `disable` ou `password`). Inclua `code` ao ativar ou se já estiver ativo. Para trocar a senha, inclua `newPassword`. Encerra as outras sessões da conta. |
| GET `/auth/me` | Retorna identidade e permissões ou apenas `{"requiresTotp":true}` durante a ativação obrigatória. Nesse estado, somente a configuração do segundo fator e o ciclo da sessão estão disponíveis. Ao ativar, substitua os cookies pelos novos, inclusive no modo local. |
| POST `/auth/refresh` e `/auth/logout` | Renovam ou encerram a sessão por cookie. |
| GET e POST `/users` | `manageUsers`. Lista ou cria usuários comuns sem acesso inicial. O e-mail é opcional. |
| PATCH `/users/{id}/access` | Somente administrador. Atualiza `isActive`, `serverAccess`, `permissions` e `serverPermissions` de uma conta comum. Envie a `accessRevision` devolvida em `GET /users` para detectar edições concorrentes (HTTP 409). |
| GET `/servers` | Retorna os servidores visíveis com as permissões efetivas de cada um em `permissions`. |

O exemplo abaixo libera dois servidores e personaliza `ilha`. Os campos omitidos de `permissions` são preservados. Quando enviado, `serverPermissions` substitui o mapa inteiro de personalizações. Use apenas IDs acessíveis e as permissões `viewLogs`, `useConsole`, `viewServerFiles`, `useServerFiles` e `changeServerVersion`.

```json
{
  "serverAccess": ["ilha", "vila"],
  "permissions": {"accessAllServers": false, "viewLogs": true},
  "serverPermissions": {"ilha": ["viewLogs", "useConsole"]}
}
```

## Inspeção offline

- `GET /health` responde `Server is running`.
- `GET /servers` exige sessão e retorna HTTP 401 sem ela. Os exemplos em `fixtures/servers` não são importados.
- O comando abaixo lê um diretório de configurações, escreve o resumo no terminal e encerra sem abrir a porta HTTP.

```bat
dev.cmd run --release --locked -- inspect fixtures/servers
```

O leitor procura `<id>/server.json` e exige que o ID corresponda à pasta. Ele ignora pastas ocultas, arquivos auxiliares, `servers.json` e Compose. Configurações inválidas geram aviso e os demais servidores continuam disponíveis. Nenhum arquivo de servidor é alterado.

A resposta contém `id`, `serverName`, `motd`, `port`, `serverType` e `active`. A porta é uma string. Como no painel atual, `active` indica a existência de `mc-data`. O estado online depende de uma consulta separada ao Docker.

## Verificação

```bat
dev.cmd fmt -- --check
dev.cmd clippy --release --locked --all-targets -- -D warnings
dev.cmd test --release --locked
```

Para incluir os testes de integração, use `dev.cmd test --release --locked -- --include-ignored`. Eles requerem Docker local e a imagem `postgres:18-alpine` em cache. O teste `modrinth_download` usa internet para consultar o catálogo e baixar o Lithium e o LuckPerms em pasta temporária, sem executar os JARs. Para omiti-lo, acrescente `--skip modrinth_download` após `--include-ignored`. Um teste usa apenas o utilitário sleep da imagem, sem PostgreSQL, Minecraft ou portas publicadas. Ele valida os manifestos Compose, a montagem e o ciclo de vida. Os demais verificam arquivamento, permissões, edições, isolamento de arquivos, agendamento, retenção e restauração. O teste de links físicos precisa de permissão para criar um link dentro da pasta temporária.

### Inicialização real com modpack

Os testes de inicialização real só iniciam o jogo com `MINEPANEL_TEST_EULA=TRUE`. Se você leu e aceita a [EULA do Minecraft](https://www.minecraft.net/eula) para esses testes, execute os comandos abaixo no PowerShell dentro da pasta do projeto. O filtro seleciona Forge e NeoForge.

```powershell
$env:MINEPANEL_TEST_EULA = "TRUE"
try {
    .\dev.cmd test --release --locked minecraft_modpack_boot -- --ignored --skip minecraft_modpack_boot_fabric --nocapture --test-threads=1
} finally {
    Remove-Item Env:MINEPANEL_TEST_EULA
}
```

Para testar apenas um carregador, use o nome da tabela no lugar de `minecraft_modpack_boot` e remova `--skip minecraft_modpack_boot_fabric`. Para incluir os três, remova apenas a opção `--skip` e seu argumento.

| Teste | Carregador | Conteúdo do .mrpack |
| --- | --- | --- |
| `minecraft_modpack_boot_forge` | Forge 54.1.22 | Tree Harvester 9.1 e Collective 8.3 |
| `minecraft_modpack_boot_neoforge` | NeoForge 21.4.161 | Tree Harvester 9.1 e Collective 8.3 |
| `minecraft_modpack_boot_fabric` | Fabric Loader 0.18.4 | Lithium 0.15.3 e Fabric API 0.119.4 |

Cada teste importa e ativa um pacote mínimo pelo painel em um servidor temporário do Minecraft Java 1.21.4. O teste Fabric também instala Tree Harvester pelo catálogo e verifica se o Collective é instalado uma única vez. A execução requer internet, Docker com contêineres Linux, uma porta livre de loopback e 2 GiB de heap por servidor. Os testes iniciam um servidor por vez.

O teste confere o carregador e os mods, aguarda `Done` e o estado `healthy` e envia `list` por RCON. Em Forge e NeoForge, consulta também os pacotes de dados ativos. Para Forge e NeoForge, o teste também para o servidor, remove o contêiner e cria outro com o mesmo volume e mundo. Ao final, confere `world/level.dat` e os hashes SHA-512 dos JARs, remove o contêiner e exclui o volume e o perfil temporários. A imagem Java 21 permanece no cache do Docker.

O tempo de preparação depende da conexão, da imagem em cache e dos recursos disponíveis no Docker Desktop. O teste aguarda até uma hora por carregador, informa o tempo de espera a cada minuto e renova a sessão do painel se ela expirar antes da parada. Se o contêiner encerrar durante a inicialização, consulte as últimas linhas do log exibidas pelo teste. Se a remoção do contêiner falhar, a pasta temporária é preservada e o teste informa o caminho.

### Carga de jogadores no Forge e NeoForge

O modo opcional de carga substitui a recriação do contêiner por três etapas com 0, 5 e 10 clientes Mineflayer. Exige Node.js 22 ou superior, npm e o Docker Linux com cgroup v2. Confira se o Docker já está respondendo. Se você aceita a EULA para os servidores temporários, execute no PowerShell na raiz do projeto.

```powershell
npm.cmd ci --prefix bench/players --ignore-scripts --no-fund --no-audit
$env:MINEPANEL_TEST_EULA = "TRUE"
$env:MINEPANEL_TEST_PLAYERS = "TRUE"
try {
    .\dev.cmd test --release --locked minecraft_modpack_boot -- --ignored --skip minecraft_modpack_boot_fabric --nocapture --test-threads=1
} finally {
    Remove-Item Env:MINEPANEL_TEST_PLAYERS, Env:MINEPANEL_TEST_EULA
}
```

Somente o executável de testes cria esses servidores sem autenticação de contas, com porta aleatória publicada em `127.0.0.1`. O servidor usa 2 GiB de heap e limite de 3 GiB, mundo plano com semente `12142026`, modo criativo, dificuldade pacífica, visão de 8 chunks e simulação de 6. Os bots caminham e saltam perto do ponto inicial. A pausa automática fica desativada para medir o servidor vazio.

Após 15 segundos de aquecimento por etapa, o teste registra 9 amostras separadas por pelo menos 5 segundos. Confere os jogadores via RCON em cada amostra e verifica o deslocamento de cada cliente. As linhas `RESULT` mostram o resumo. Os arquivos `target/mpr-mc-test-*-FORGE.json` e `target/mpr-mc-test-*-NEOFORGE.json` incluem as leituras de cada etapa concluída.

- **TPS** divide a variação de `time query gametime` pelo tempo decorrido em `/proc/uptime`.
- **CPU** usa a variação de `usage_usec` do contêiner. 100% equivale a um núcleo lógico ocupado.
- **Memória** mostra a média e o maior valor amostrado de `memory.current` menos `inactive_file`, em MiB. Os bots rodam fora do contêiner.

As etapas são sequenciais e compartilham o mesmo mundo de cada carregador. A JVM e o cache podem mudar durante a execução. Essa carga curta não simula exploração de terreno novo, combate ou grandes modpacks.

### Latência da API

Para medir a latência com a API em execução, abra outro PowerShell na pasta do projeto e rode

```powershell
.\measure.ps1 -Port 8092 -Requests 1000
.\measure.ps1 -Port 8092 -Requests 1000 -Authenticated
```

O script mede `/health`. Com `-Authenticated`, ele pede uma conta local, mede também `/servers` e encerra a sessão de teste. Use uma conta com acesso aos mesmos servidores em cada execução. O cliente faz uma solicitação por vez. Descarta 50 aquecimentos por rota e mede o tempo até receber todo o corpo. P50 é a mediana. P95 é o tempo em que 95% das requisições terminaram.

Medições locais em modo release com 1.000 requisições por rota e dois servidores fictícios. A segunda execução usou uma conta de administrador. Os tempos estão em milissegundos.

| Versão | Rota | P50 | P95 |
| --- | --- | ---: | ---: |
| Inicial | `/health` | 0,167 | 0,231 |
| Inicial | `/servers` | 0,171 | 0,219 |
| Com SQLite | `/health` | 0,230 | 0,291 |
| Com SQLite e sessão | `/servers` | 0,301 | 0,420 |

O catálogo ainda fica em memória. A rota protegida valida o JWT e consulta a sessão e os acessos no SQLite. O tempo de login fica fora da medição. As execuções ocorreram em momentos diferentes e não isolam o custo da autenticação. A comparação com o NestJS ainda precisa reproduzir a reconciliação do índice em disco, com os mesmos dados, hardware, concorrência e clientes.

## Migração por etapas

Comparação com o `minepanel-swift` em `ca7ebcb`. A ordem após a primeira etapa é uma proposta. Cada linha indica uma entrega que pode ser testada separadamente.

| Etapa | O que já funciona no Rust | O que falta para a próxima entrega desse grupo |
| --- | --- | --- |
| 1. Usuários e acessos | Cadastro, busca, ativação e permissões por servidor | Convites, edição do perfil e gestão de papéis ficam para uma etapa posterior. |
| 2. Configuração do servidor | Criação, edição de jogo, recursos e rede, validação de portas, aviso de aplicação pendente, troca de versão e arquivamento | Opções avançadas de inicialização e encerramento automático ficam para outra etapa. |
| 3. Modelos e mundos | Modelos prontos, importação, exportação e troca de mundo por servidor | Clonar configurações, salvar modelos e reutilizar mundos em uma biblioteca compartilhada. |
| 4. Monitoramento e alertas | Métricas, histórico, avisos locais e console | Configurar alertas e enviar notificações para integrações como Discord. |
| 5. Catálogos | Modrinth, modpacks e envio de arquivos locais | Integrar o catálogo CurseForge e o gerenciamento de complementos Bedrock. |
| 6. Administração | Login local, sessões, TOTP e tarefas agendadas | Planejar separadamente auditoria, tokens de API, SSO e configuração de proxy. |

## Referência

Base local `minepanel-swift`, revisão `ca7ebcb`. Contratos consultados em `backend/src/app.service.ts`, `backend/src/server-management/dto/server-list-item.dto.ts` e `backend/src/docker-compose/server-store.service.ts`. Projeto original [Minepanel](https://github.com/Ketbome/minepanel), de Pablo Moraga Sandoval (Ketbome) e colaboradores. Veja [LICENSE](LICENSE) e [TRADEMARK.md](TRADEMARK.md).
