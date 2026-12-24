# v1.1.2 - Botão Atualizar tudo em Essenciais e cabeçalho simplificado

## Novidades desta versão

- **Cabeçalho superior simplificado:** removida a etiqueta de versão ao lado dos idiomas (`PT · EN · ES · RU`), mantendo a versão atual exibida de forma centralizada na faixa inferior de status e atualizações.
- **Botão `Atualizar tudo` na aba Essenciais:** adicionado botão na barra superior da aba *Essenciais* (traduzido em PT, EN, ES e RU) para instalar ou atualizar sequencialmente, um por vez, todos os componentes pendentes — pulando automaticamente os que já estão instalados e atualizados.

# v1.1.1 - Novo ícone, tela cheia dinâmica, status Analisando e correção do OpenAL

## Novidades desta versão

- **Novo ícone do aplicativo e logotipo interno:** novo ícone em grafite fosco com cantos arredondados estilo tile, brilho âmbar na base e abóbora ampliada/centralizada (sem texto) para maior visibilidade na Área de Trabalho e Barra de Tarefas, além de logotipo interno do cabeçalho sem borda quadrada e com aura laranja suave.
- **Banner e colunas dinâmicos em tela cheia:** o banner hero agora expande proporcionalmente quando o programa é maximizado, posicionando as opções sem vácuo inferior e mantendo o layout compacto em janelas menores.
- **Status animado `Analisando...` nos 4 idiomas:** durante a verificação inicial dos pacotes, todos os botões exibem a animação `Analisando` (`.`, `..`, `...`) sem deslocamento horizontal enquanto a checagem inicia em paralelo desde a abertura do aplicativo.
- **Verificação online ampliada (Java e OpenAL):** além de Visual C++ AIO, .NET Framework 4.8.1 e .NET 10.0 SDK, o verificador agora compara também **Java (JRE)** e **OpenAL 1.1** com as versões oficiais mais recentes.
- **Nova imagem de pré-visualização (`preview.png`):** atualizada refletindo a interface `v1.1.1`, o banner e o novo logotipo.

## Correções de bugs

- **OpenAL 1.1 pedindo atualização em toda abertura:** corrigido o falso aviso recorrente de atualização verificando a versão de ambas as DLLs (`System32` e `SysWOW64`) além do registro da versão instalada (`OpenALVersion`) após a conclusão da instalação.

# v1.1.0 - Redesign completo Centered Signal, status de pacotes e correções

## Novidades desta versão

- **Redesign completo da interface (Centered Signal):** visual unificado em grafite escuro, tipografia refinada (`Space Grotesk` + `Instrument Sans`), navegação superior contínua sem barra lateral, banner cinematográfico centralizado na tela inicial, faixa única para hardware/atualizações e layout limpo em duas colunas em todo o aplicativo e modais.
- **Detecção real de status dos pacotes (`Instalar`, `Atualizar`, `Instalado`):** ao abrir o programa, o backend verifica localmente os runtimes instalados (DirectX, Visual C++ AIO, .NET Framework 4.8.1, .NET 10.0 SDK, XNA 4.0, OpenAL 1.1, Java e aplicativos Xbox da Microsoft Store) e sinaliza automaticamente quando há atualização disponível para cada componente.
- **Controles rápidos na tela inicial:** instalação e atualização dos principais runtimes, alternância segmentada de Plano de Energia e Efeitos Visuais, limpeza de temporários e atalhos diretos sincronizados em tempo real com as abas internas.
- **Interface mais limpa:** remoção do aviso visual fixo de Administrador no cabeçalho, mantendo toda a elevação e verificações de permissão normalmente.

## Correções de bugs

- **Sincronização entre telas e notificações do OpenAL:** corrigido o disparo prematuro de conclusão durante etapas intermediárias da extração do OpenAL Soft; agora o status de pacote concluído e a notificação nativa do Windows só são emitidos após a finalização completa e ficam sincronizados entre a tela inicial e a aba *Essenciais*.
- **Logs e estado dos botões em múltiplos idiomas:** corrigido o prefixo numérico bruto nos logs de ponto de restauração (agora exibido como `[restore]`) e garantido que botões em execução restaurem o texto no idioma ativo caso o usuário troque de idioma durante uma tarefa.
- **Contagem exata na limpeza de temporários e atalho `Esc`:** corrigida a contagem de diretórios pai como arquivos ignorados em `clean_temp_files` e adicionado fechamento via tecla `Esc` nos modais do Guia Rápido e tutoriais.

# v1.0.5 - Correções no Guia Rápido (Bug Fix)

## Correções desta versão

- **Bug Fix no Guia Rápido**: corrigido um problema de mapeamento na reprodução dos vídeos tutoriais entre etapas e idiomas (`PT`, `EN`, `ES` e `RU`), garantindo que cada guia exiba corretamente o vídeo correspondente.

# v1.0.4 - Logs dinâmicos nos 4 idiomas e novos vídeos do Guia Rápido

## Novidades desta versão

- **Logs dinâmicos nos 4 idiomas (PT, EN, ES e RU)**: todas as mensagens das abas de instalação, manutenção e ponto de restauração (progresso, status, avisos, spinner e erros amigáveis) agora seguem o idioma selecionado no aplicativo — inclusive atualizando ao vivo todo o histórico já exibido nos logs ao trocar de idioma.
- **Novos vídeos do Guia Rápido**: substituição dos 16 vídeos do Guia Rápido (`PT`, `EN`, `ES` e `RU`) embutidos no executável portátil, já atualizados com a identidade oficial **Regirako: Essential Pack**.

# v1.0.3 - Correção do instalador XNA 4.0 e notificações detalhadas no Windows

## Novidades desta versão

- **Correção no Microsoft XNA Framework 4.0 (Erro 1316 / código 1603)**: o instalador agora usa o nome canônico oficial `xnafx40_redist.msi` em pasta temporária isolada, valida a assinatura binária MSI e detecta instalações antigas registradas com cache divergente no Windows Installer para reparar e reinstalar automaticamente sem falhar com código `1603`.
- **Notificações do Windows com o nome do programa instalado**: as notificações nativas agora exibem claramente o título da conclusão (`Instalação concluída`) e o nome completo do processo/aplicativo instalado diretamente na pré-visualização da Central de Ações do Windows (nos 4 idiomas: PT, EN, ES e RU).

# v1.0.2 - Correção da Microsoft Store, filtro de GPU virtual e ícones refinados

## Novidades desta versão

- **Correção crítica nos downloads da Microsoft Store**: decodificação de entidades HTML (`&amp;` -> `&`) nas URLs do catálogo da Store, resolvendo falhas `HTTP 403 Forbidden` em todos os 7 aplicativos Xbox / Gaming Services.
- **Versão mais recente e dependências automáticas na Store**: `pick_best_package` agora escolhe a versão mais nova do bundle (evitando selecionar versões antigas de Game Bar, Game Bar Plugin e Xbox TCUI) e, quando o Windows reportar dependências ausentes (`0x80073CF3`), baixa e injeta automaticamente os pacotes `x64` necessários via `-DependencyPath`.
- **Detecção limpa de placa de vídeo**: filtro para ocultar adaptadores de vídeo virtuais (como `Parsec Virtual Display Adapter`, `ROOT\DISPLAY`, `spacedesk` e `Microsoft Basic Display`) quando há uma GPU física detectada, mantendo apenas a placa real do usuário e a versão do driver.
- **Ícones mais profissionais**: substituição dos ícones de contorno genéricos da página inicial e das bolinhas da barra lateral por ícones duotone sob medida com acabamento neutro sem excesso de brilho neon.

# v1.0.1 - Correções de estabilidade, auto-update e instaladores

## Novidades desta versão

- **Correção na detecção de assets do auto-updater no GitHub**: suporte aos nomes escapados com pontos pelo GitHub Releases (`Regirako.-.Essential.Pack.exe`) via leitura de `label` e remoção de prefixo estendido `\\?\` no script PowerShell de substituição automática.
- **Instaladores e downloads mais confiáveis**: verificação explícita de status HTTP de sucesso antes de processar respostas da API do GitHub e das páginas oficiais (Microsoft, Java, .NET, XNA, OpenAL Soft e Visual C++ AIO), evitando falhas silenciosas ou tentativa de download em páginas HTML de erro.
- **Status real para aplicativos Microsoft Store**: falhas no `Add-AppxPackage` agora retornam erro real à interface em vez de reportar conclusão bem-sucedida incorretamente.
- **Progresso sem atraso artificial e limpeza automática**: encerramento imediato da contagem de progresso ao concluir o instalador (com emissão de `100%` apenas em sucesso) e remoção automática dos arquivos temporários baixados/extraídos em `%TEMP%`.
- **Limpeza recursiva e proteção da interface**: `clean_temp_files` agora limpa subpastas aninhadas recursivamente ignorando links simbólicos; handlers dos botões da aba Otimização protegidos com `try/finally` para evitar bloqueio definitivo da UI em caso de erro; escape de `\u2028`/`\u2029` no IPC para WebView2 e padronização de resposta de erro em `open-external`.

# v1.0.0 — Regirako: Essential Pack (Migração Completa para Rust)

## Novidades desta versão
- **Reestruturação completa para Rust puro:** todo o backend foi reescrito em Rust, removendo completamente Electron, Node.js, `node_modules` e o Chromium embarcado.
- **Interface nativa leve com WebView2:** o visual, animações, suporte a 4 idiomas (`PT`, `EN`, `ES`, `RU`) e os vídeos de fundo e do guia rápido foram mantidos idênticos usando o Microsoft Edge WebView2 nativo do Windows com streaming `HTTP 206 Range`.
- **Nome oficial atualizado:** aplicativo renomeado para **Regirako: Essential Pack** e executável portable para **Regirako - Essential Pack.exe**.
- **Edição Portable autocontida e auto-atualizável:** todos os recursos, ícones e vídeos ficam embutidos em um único `Regirako - Essential Pack.exe`, agora com sistema interno de atualização que baixa o novo portable direto do GitHub Releases, substitui o antigo no mesmo local e reinicia automaticamente.

## Correções de bugs e melhorias técnicas
- **Detecção real de Administrador:** substituição da verificação assíncrona anterior pela checagem síncrona via API Win32 (`IsUserAnAdmin`), além de manifesto UAC (`requireAdministrator`) e ícone nativo no executável.
- **Correção no Microsoft XNA Framework 4.0:** resolução do timeout na consulta da página oficial usando cliente HTTP nativo (`reqwest` com `native-tls`).
- **Correção no .NET 10.0 SDK:** leitura correta do cabeçalho `Content-Length` no CDN oficial da Microsoft para exibir e validar o tamanho real do instalador.
- **Correção no fallback do Java (JRE):** busca recursiva corrigida para localizar qualquer arquivo `.msi` extraído caso a instalação silenciosa padrão falhe.
- **OpenAL Soft aprimorado:** extração nativa de `.zip` diretamente em Rust (sem depender de ferramentas externas) com cópia das DLLs x64 para `System32` e x86 para `SysWOW64`, validando assinatura PE (`MZ`).
- **Otimização e limpeza mais rápidas:** leitura/escrita direta no Registro do Windows (`VisualFXSetting`) sem abrir PowerShell, decodificação correta de saída OEM/UTF-8 do `powercfg` e deduplicação de pastas na limpeza de arquivos temporários.
- **Integração com GitHub Releases:** verificador e instalador de atualizações conectado ao repositório `Regirako/Regirako-essential-pack`.
