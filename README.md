<div align="center">

# Regirako: Essential Pack

**Utilitário portátil em Rust para preparar, otimizar e manter seu PC Windows pronto para qualquer jogo.**

[![Plataforma](https://img.shields.io/badge/Windows-10%20%2F%2011%20(x64)-0078D6?style=for-the-badge&logo=windows&logoColor=white)](https://github.com/Regirako/Regirako-essential-pack/releases/latest)
[![Tecnologia](https://img.shields.io/badge/Rust-WebView2%20Nativo-FF7A1A?style=for-the-badge&logo=rust&logoColor=white)](https://github.com/Regirako/Regirako-essential-pack)
[![Formato](https://img.shields.io/badge/Formato-Portable%20(.exe%20%C3%BAnico)-18181B?style=for-the-badge)](https://github.com/Regirako/Regirako-essential-pack/releases/latest)
[![Idiomas](https://img.shields.io/badge/Idiomas-PT%20%7C%20EN%20%7C%20ES%20%7C%20RU-27272A?style=for-the-badge)](#experi%C3%AAncia-e-recursos)
[![Release](https://img.shields.io/github/v/release/Regirako/Regirako-essential-pack?style=for-the-badge&label=Vers%C3%A3o&color=22C55E)](https://github.com/Regirako/Regirako-essential-pack/releases/latest)

[Baixar Última Versão (Portable)](https://github.com/Regirako/Regirako-essential-pack/releases/latest) · [Notas de Atualização](RELEASES.md) · [Reportar Problema](https://github.com/Regirako/Regirako-essential-pack/issues)

<br />

<img src="https://github.com/Regirako/Regirako-essential-pack/blob/main/preview.png" alt="Interface do Regirako: Essential Pack" width="900" />

</div>

---

## Sobre o Projeto

**Regirako: Essential Pack** reúne em um único executável portátil tudo o que um PC com Windows precisa após a formatação — ou quando surgem erros de inicialização, DLLs ausentes, quedas de desempenho e falhas em jogos.

Construído com backend nativo em **Rust** e interface renderizada via **Microsoft Edge WebView2** do próprio Windows, o aplicativo elimina dependências pesadas e entregas tradicionais de instalador: basta baixar e executar. Ele baixa os runtimes diretamente das fontes oficiais, detecta sua GPU automaticamente, automatiza diagnósticos do sistema e conta com **atualização automática integrada dentro do próprio aplicativo**.

---

## Funcionalidades

### 1. Programas Essenciais
Instalação silenciosa e automatizada dos principais pacotes exigidos por jogos modernos e clássicos, com barra de progresso estimada e log detalhado em tempo real:

| Categoria | Componentes incluídos |
| :--- | :--- |
| **Aplicativos e Runtimes Windows** | • **DirectX End-User Runtime** (bibliotecas atuais e legadas 9.0c e anteriores)<br>• **Visual C++ Redistributable AIO** (todas as versões x86 e x64)<br>• **.NET Framework 4.8.1 Runtime**<br>• **.NET 10.0 SDK** (inclui Runtimes .NET, ASP.NET Core e .NET Desktop)<br>• **Microsoft XNA Framework 4.0**<br>• **OpenAL 1.1 (OpenAL Soft)** com instalação nativa de DLLs x64 (`System32`) e x86 (`SysWOW64`)<br>• **Java (JRE 64 bits Off-line)** |
| **Microsoft Store & Xbox** | • **Xbox Installer Gaming App** · **Gaming Services** · **Game Bar**<br>• **Xbox Game Bar Plugin** · **Xbox TCUI** · **Xbox Identity Provider** · **Xbox Devices** |

### 2. Drivers da Placa de Vídeo
- **Detecção automática de hardware:** identifica a GPU instalada (`AMD`, `NVIDIA` ou `Intel`), fabricante e versão do driver via WMI/CIM, destacando os fabricantes compatíveis.
- **Acesso direto aos drivers oficiais:** links diretos para as páginas oficiais da AMD Radeon, NVIDIA GeForce e Intel Graphics.
- **Display Driver Uninstaller (DDU):** atalho rápido com orientação para remoção completa de drivers corrompidos antes de uma instalação limpa.

### 3. Manutenção do Computador
- **Execução de Comandos:** abre janelas elevadas do Prompt de Comando para rodar `sfc /scannow`, `DISM /Online /Cleanup-Image /RestoreHealth` e `ipconfig /flushdns`, mantendo a janela aberta ao final para conferência.
- **Orientações ao Usuário:** tutoriais passo a passo com comandos copiáveis em um clique para `chkdsk /f /r` e `chkdsk /scan`.
- **Otimização Rápida:**
  - Alternância automática do **Plano de Energia do Windows** entre *Alto Desempenho* e *Equilibrado* (cria ou reutiliza a instância existente).
  - Alternância dos **Efeitos Visuais do Windows** entre *Modo Desempenho* e *Modo Padrão* diretamente pelo Registro.
  - **Limpeza Permanente de Arquivos Temporários** (`%TEMP%`, `Windows\Temp`, `INetCache` e `WebCache`), ignorando arquivos em uso com segurança e exibindo o espaço liberado em MB.

### 4. Programas Recomendados
Curadoria direta para download oficial de utilitários e ferramentas voltadas a jogos:
- **Utilitários:** `7-Zip`, `WinRAR`, `VLC Media Player`, `Free Download Manager`, `qBittorrent`, `Revo Uninstaller` e `TreeSize`.
- **Para Games:** `Steam`, `Cloudflare WARP 1.1.1.1` e `Radmin VPN`.

### 5. Pontos de Restauração
- Criação de **Ponto de Restauração do Windows** em um clique antes de alterações no sistema.
- Atalho direto para abrir a ferramenta nativa de **Restauração do Sistema (`rstrui.exe`)**.

---

## Experiência e Recursos

- **100% Portátil (Arquivo Único):** todos os recursos, ícones e guias já estão embutidos no `.exe` sem criar pastas de instalação ou arquivos temporários ao lado do executável.
- **Atualização Automática Integrada:** verifica novos lançamentos no GitHub Releases; ao clicar em **Atualizar**, baixa a nova versão, valida o executável, substitui o portable antigo no mesmo diretório e reinicia automaticamente.
- **Guia Rápido Interativo:** passo a passo visual com vídeos demonstrando a ordem recomendada para preparar o PC.
- **Multilíngue em Tempo Real:** suporte completo a **Português (`PT`)**, **Inglês (`EN`)**, **Espanhol (`ES`)** e **Russo (`RU`)**.
- **Busca Instantânea e Notificações:** filtro em tempo real em todas as abas e notificações nativas do Windows ao concluir instalações.

---

## Como Usar

1. Acesse a página de **[Releases](https://github.com/Regirako/Regirako-essential-pack/releases/latest)** e baixe **`Regirako - Essential Pack.exe`**.
2. Execute o arquivo (o aplicativo solicitará elevação de **Administrador** via UAC para instalar pacotes e aplicar ajustes do sistema).
3. Se você está usando o programa pela primeira vez, clique em **Abrir guia rápido** na tela inicial para seguir a ordem recomendada.

### Requisitos do Sistema
- **Sistema Operacional:** Windows 10 ou Windows 11 (64 bits)
- **Runtime de Interface:** Microsoft Edge WebView2 Runtime *(nativo no Windows 11 e na maioria das instalações atualizadas do Windows 10)*
- **Permissões:** Privilégios de Administrador
- **Conexão:** Acesso à internet para download dos runtimes, pacotes da Store e checagem de atualizações

---

<div align="center">

Distribuído sob a licença **[MIT](LICENSE)**.

</div>
