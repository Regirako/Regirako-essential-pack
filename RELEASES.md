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
