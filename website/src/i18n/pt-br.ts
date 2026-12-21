import type { TranslationKey } from "./en";

// Brazilian Portuguese. Same keys as `en.ts`; a missing one is a build error.
export const ptBR: Record<TranslationKey, string> = {
  "common.beta": "Beta",
  "common.download": "Baixar",
  "common.github": "GitHub",
  "common.privacy": "Privacidade",
  "common.support": "Suporte",
  "common.changelog": "Novidades",
  "common.language": "Idioma",
  "common.toPortuguese": "Português",
  "common.toPortugueseAria": "Ver o site em português",
  "common.toEnglish": "English",
  "common.toEnglishAria": "Ver o site em inglês",
  "common.notReleased": "Ainda não lançado",

  "home.title": "Navegador Perseus · O navegador rápido e silencioso",
  "home.description":
    "Perseus é o navegador rápido e silencioso: Espaços, uma barra lateral e uma barra de comandos, com a web no meio. Nativo, de código aberto e construído sobre o Chromium.",
  "home.hero.title": "O navegador rápido e silencioso",
  "home.demo.aria": "Uma demonstração do Perseus para clicar e explorar",
  "home.demo.note": '<a href="#download">Experimente o Perseus de verdade</a>, é mais rápido.',
  "home.demo.noscript":
    "A demonstração precisa de JavaScript. Sem ele: imagine uma barra lateral de abas à esquerda, uma página à direita e nada mais.",
  "home.features.title": "O que ele faz melhor",
  "home.features.subtitle": 'E se algo faltar, <a href="{github}">você pode construí-lo</a>.',
  "home.bench.title": "Como ele se sai",
  "home.bench.sample": "Números de exemplo, ainda não medidos",
  "home.known.title": "Problemas conhecidos",
  "home.known.intro": "Perseus está em beta. Isto é o que ele ainda não faz.",
  "home.known.1": "Sem passkeys e sem login com o Windows Hello.",
  "home.known.2": "Sem gerador de senhas.",
  "home.known.3":
    "As notificações de um site só chegam enquanto a aba estiver aberta. Não há notificações push.",
  "home.known.4": "Requer {requires}.",
  "home.known.5":
    'Encontrou outra coisa? Escolha Ajuda › Enviar comentários no Perseus ou abra uma issue no <a href="{support}">GitHub</a>.',
  "home.closing.title": "Baixe o Perseus",
  "home.closing.free": "Grátis e de código aberto.",
  "home.closing.requires": "Windows 10 ou posterior.",
  "home.closing.download": "Baixar para Windows",

  "feature.spaces.title": "Espaços",
  "feature.spaces.body":
    "Um para o trabalho, um para casa, um para aquilo que você constrói à noite. Cada um tem suas próprias abas e cores, e pode manter seus próprios logins.",
  "feature.bar.title": "Uma barra para tudo",
  "feature.bar.body":
    "Ctrl+T e digite. Ela pesquisa na web, pula para uma aba já aberta, executa um comando ou faz a conta.",
  "feature.split.title": "Visão dividida",
  "feature.split.body":
    "Arraste uma aba para um lado da página. Arraste a divisória para dar mais espaço a um deles.",
  "feature.peek.title": "Espiar",
  "feature.peek.body":
    "Clique com Shift em um link e ele abre numa janelinha sobre a página. Mantenha-o ou deixe-o ir.",
  "feature.ext.title": "Suas extensões do Chrome",
  "feature.ext.body":
    "Instale direto da Chrome Web Store. Cada espaço pode ter seu próprio conjunto.",
  "feature.bento.answer": "Resposta",
  "feature.bento.switch": "Ir para a aba",
  "feature.bento.search": "Pesquisar",

  "peek.title": "Este é o Perseus.",
  "peek.body":
    "O de verdade é um aplicativo para Windows. Clique com Shift em um link, como <u>a página de privacidade</u>, e ele abre numa janelinha sobre a página. Mantenha como aba ou deixe-o ir.",
  "peek.host": "browsewithorbit.com/privacy",
  "peek.page.title": "Privacidade",
  "peek.page.body": "O que o Perseus guarda no seu PC e as poucas coisas que ele envia.",
  "peek.page.strong": "Sem anúncios e sem precisar de conta.",
  "peek.page.after":
    "Sua navegação fica no seu PC. A única coisa que contamos é quantas pessoas usam o Perseus, anonimamente.",

  "bench.launch.name": "Abertura",
  "bench.launch.what": "Do início do app até a janela aparecer na tela.",
  "bench.rest.name": "Memória em repouso",
  "bench.rest.what": "O navegador inteiro com uma página pequena aberta, deixado em paz.",
  "bench.ten.name": "Dez sites",
  "bench.ten.what": "O que os mesmos dez sites acrescentam depois de abertos e acomodados.",

  "demo.tab.welcome": "Bem-vindo ao Perseus",
  "demo.tab.privacy": "Privacidade · Perseus",
  "demo.address.placeholder": "Pesquise ou digite um endereço",
  "demo.address.aria": "Pesquise ou digite um endereço",
  "demo.command.aria": "Barra de comandos",
  "demo.command.placeholder": "Pesquise ou digite uma URL...",
  "demo.newTab": "Nova aba",
  "demo.empty": "Nada aberto aqui ainda. Clique em Nova aba.",
  "demo.clearToday": "↓ Limpar",
  "demo.clearToday.title": "Limpar as abas de hoje",
  "demo.space.work": "Trabalho",
  "demo.space.home": "Casa",
  "demo.space.project": "Projeto pessoal",
  "demo.space.new": "Novo espaço",
  "demo.space.name": "Espaço {number}",
  "demo.space.aria": "Espaço {name}",
  "demo.command.split": "Visão dividida",
  "demo.command.split.hint": "dividir duas colunas lado a lado",
  "demo.command.sidebar": "Alternar barra lateral",
  "demo.command.sidebar.hint": "ocultar mostrar",
  "demo.command.nextSpace": "Próximo espaço",
  "demo.command.previousSpace": "Espaço anterior",
  "demo.command.newSpace": "Novo espaço",
  "demo.command.pin": "Fixar aba",
  "demo.command.pin.hint": "desafixar",
  "demo.command.duplicate": "Duplicar aba",
  "demo.command.duplicate.hint": "copiar clonar",
  "demo.command.close": "Fechar aba",
  "demo.command.reopen": "Reabrir aba fechada",
  "demo.command.reopen.hint": "desfazer restaurar",
  "demo.command.reload": "Recarregar",
  "demo.command.reload.hint": "atualizar",
  "demo.command.nextTab": "Próxima aba",
  "demo.command.previousTab": "Aba anterior",
  "demo.command.clearToday": "Limpar hoje",
  "demo.command.clearToday.hint": "abas não fixadas",
  "demo.result.switch": "Ir para a aba",
  "demo.result.answer": "Resposta",
  "demo.result.open": "Abrir",
  "demo.result.searchWikipedia": "Pesquisar na Wikipédia",
  "demo.button.toggleSidebar": "Alternar barra lateral",
  "demo.button.back": "Voltar",
  "demo.button.forward": "Avançar",
  "demo.button.reload": "Recarregar",
  "demo.button.extensions": "Extensões",
  "demo.button.closeTab": "Fechar aba",
  "demo.button.openAsTab": "Abrir como aba",
  "demo.button.close": "Fechar",
  "demo.unknown.title": "{host} pode não aparecer aqui.",
  "demo.unknown.body":
    "A maioria dos sites recusa ser exibida dentro de outra página, e esta demonstração é uma página. O Perseus de verdade é um navegador e abre qualquer coisa.",
  "demo.unknown.try": "Tentar mesmo assim",
  "demo.unknown.open": "Abrir em uma nova aba",
  "demo.welcome.title": "Este é o Perseus. Bom, um esboço dele.",
  "demo.welcome.lead":
    "O de verdade é um aplicativo para Windows. Esta janela é desenhada na página que você está lendo, mas o que está nas abas não é: cada uma é o próprio site, carregado quando você a abre. Role, clique, explore.",
  "demo.welcome.spaces":
    "Clique nos ícones no fim da barra lateral. Cada espaço tem suas próprias abas e cores.",
  "demo.welcome.commandBar":
    "Clique no campo de endereço ou em Nova aba e digite o nome de uma aba, um comando como “visão dividida”, um endereço ou uma conta como ",
  "demo.welcome.peek.before": "Clique com Shift em um link, como ",
  "demo.welcome.peek.link": "a página de privacidade",
  "demo.welcome.peek.after": ", e ele abre numa janelinha sobre a página.",
  "demo.welcome.split": "Duas páginas lado a lado. Arraste a divisória entre elas.",
  "demo.welcome.sidebar": "Oculte-a para ver a página inteira e traga-a de volta pela borda esquerda.",

  "demo.welcome.row.commandBar": "Barra de comandos",
  "demo.welcome.row.sidebar": "Barra lateral",
  "demo.peek.hint": "Clique com Shift para espiar",

  // Changelog
  "changelog.title": "Novidades",
  "changelog.description": "O que mudou no Perseus, versão por versão.",
  "changelog.lede":
    "O que mudou no Perseus, versão por versão, da mais nova para a mais antiga. O Perseus se atualiza sozinho, então a versão do topo é a que você tem depois de reiniciá-lo. As notas são em inglês.",
  "changelog.unreleased": "Ainda não lançada",

  "privacy.title": "Privacidade",
  "privacy.description": "O que o Perseus guarda no seu PC e as poucas coisas que ele envia.",
  "privacy.lede":
    "O Perseus não tem anúncios e funciona sem conta. Sua navegação fica no seu PC, a menos que você entre em uma conta para sincronizá-la, e aí ela sai criptografada. Só se você disser sim, ele compartilha o uso anônimo e relatórios de falhas, e nunca os sites que você visita nem o que você digita.",
  "privacy.updated": "Atualizado em 21 de dezembro de 2026",
  "privacy.who.title": "Com quem falar",
  "privacy.who.body":
    'Perseus é grátis e de código aberto. O projeto Perseus é responsável pelos poucos dados descritos aqui. Dúvidas vão para <a href="mailto:{email}">{email}</a>.',
  "privacy.local.title": "O que fica no seu PC",
  "privacy.local.p1":
    "Seu histórico, abas abertas, Espaços, abas fixadas, cookies, senhas salvas, endereços, cartões, downloads, permissões de sites e configurações ficam armazenados no seu PC, em <code>%LOCALAPPDATA%\\Perseus Shell</code> (ou <code>%LOCALAPPDATA%\\Perseus\\User Data</code>, se você veio de uma das primeiras versões). Senhas salvas, endereços e cartões são criptografados com uma chave ligada à sua conta do Windows. Nada disso é enviado a nós, a menos que você entre em uma conta e sincronize, como explicado a seguir.",
  "privacy.local.p2":
    "Seus destaques, as notas deles e as abas adiadas também ficam aí e não são sincronizados. Se você ligar “Buscar no que as páginas dizem”, o Perseus guarda também o texto das páginas que você abre, para o Histórico encontrá-las. Isso vem desligado, nunca é enviado nem sincronizado, e é apagado quando você desliga a opção ou limpa os dados de navegação. Os destaques ficam até você removê-los.",
  "privacy.local.p2b":
    "Você pode apagar tudo em Configurações, Limpar dados de navegação, ou excluindo essa pasta. As janelas privadas mantêm cookies e histórico apenas na memória e os esquecem quando são fechadas.",
  "privacy.local.p3":
    "Ao importar de outro navegador, o Perseus lê os favoritos, o histórico e a lista de extensões desse navegador na pasta dele no seu PC. Ele não lê as senhas nem os cookies desse navegador. O que é trazido fica no seu PC como o resto.",
  "privacy.account.title": "Contas e sincronização",
  "privacy.account.p1":
    "A conta é opcional. Se você criar uma, guardamos seu email, o nome no seu cartão, seu número de membro e quando você entrou. Enviamos um código por email para você entrar. As contas ficam guardadas para nós no <a href=\"https://supabase.com\">Supabase</a>.",
  "privacy.account.p2":
    "Enquanto você está na conta com a sincronização ligada, seu histórico, favoritos, lista de extensões, configurações, espaços e abas abertas também ficam lá, e suas senhas só se você ligar essa opção. Tudo é criptografado no seu PC com um código de recuperação que só os seus computadores têm, então nem nós nem o Supabase conseguimos ler. As versões até a 0.1.45 sincronizavam histórico, favoritos e extensões sem essa criptografia; essa cópia é apagada na primeira vez que uma versão mais nova sincroniza. Você pode desligar a sincronização em Configurações, Sua conta. Para apagar sua conta e o que ela sincronizou, escreva para nós.",
  "privacy.usage.title": "Uso",
  "privacy.usage.p1":
    'O Perseus pergunta na configuração inicial se pode compartilhar o uso anônimo. Nada é enviado se você não ligar. Se você usava o Perseus antes da versão 0.1.34, a opção foi ligada para você, e o Perseus avisou uma vez, com um botão para desligar. Enquanto está ligada, o Perseus envia:',
  "privacy.usage.active": '<strong><code>active</code></strong>, no máximo uma vez por dia enquanto o Perseus está aberto, para sabermos quantas pessoas o usam e continuam usando.',
  "privacy.usage.counts": '<strong><code>usage</code></strong>: quantas vezes cada comando, configuração e parte da interface foi usado, pelo nome, como <code>command:pip</code> ou <code>setting:theme=dark</code>. Nunca o que você digitou, pesquisou ou visitou, e nunca o valor de uma configuração, a menos que seja uma palavra curta como <code>dark</code> ou <code>1</code>.',
  "privacy.usage.health": '<strong><code>started</code></strong>, <strong><code>memory</code></strong>, <strong><code>updated</code></strong> e erros de script: quanto tempo a janela levou para abrir e as placas de vídeo do computador (modelo, memória de vídeo e quantas telas cada uma comanda), quanta memória o Perseus ocupa e em quantos processos, de qual versão veio uma atualização e se ela deu certo, e em que ponto do código da interface um erro aconteceu, sem endereços nem caminhos de arquivo.',
  "privacy.usage.p2":
    "Cada um leva a versão do Perseus, a versão do Windows e um ID aleatório criado no seu PC quando você ligou a opção. O ID não diz nada sobre você ou seu PC; só nos deixa distinguir uma instalação da outra, para contar pessoas em vez de sinais. Mais dois campos dizem ao PostHog para não criar um perfil e não deduzir uma localização. Nada é enviado de uma janela anônima.",
  "privacy.usage.p3":
    'Os sinais vão para o <a href="https://posthog.com">PostHog</a>, na nuvem da UE, que os processa por nós como operador. Como qualquer requisição na internet, eles saem do seu endereço IP. Nós não o guardamos: o PostHog está configurado para descartá-lo. O PostHog guarda os sinais por {months} meses e depois os apaga.',
  "privacy.usage.p4":
    'Para quem ligou, enviamos com base no seu consentimento (Art. 7º, I da LGPD e Art. 6(1)(a) do GDPR); para quem usava o Perseus antes da 0.1.34 e manteve ligado, com base no nosso legítimo interesse em saber como o Perseus é usado para melhorá-lo (Art. 7º, IX da LGPD e Art. 6(1)(f) do GDPR). Em qualquer caso, você pode desligar a qualquer momento em Configurações, Privacidade, e a partir daí nada mais é enviado; o que estava esperando para ser enviado é descartado. O Perseus também não envia nada se <code>DO_NOT_TRACK=1</code> estiver definido. Versões compiladas a partir do código-fonte também não enviam nada: só as versões oficiais têm a chave necessária.',
  "privacy.usage.code":
    'O código que envia tudo isso é o <a href="{github}/blob/main/shell/src/telemetry.rs">shell/src/telemetry.rs</a>.',
  "privacy.crash.title": "Relatórios de falhas",
  "privacy.crash.p1":
    "Os relatórios de falhas têm uma opção própria, também desligada até você ligar, na configuração inicial ou em Configurações, Privacidade. Vale a partir da próxima vez que o Perseus abrir.",
  "privacy.crash.p2":
    "Quando o próprio Perseus falha, o relatório diz só onde no código: o arquivo e a linha, e qual parte do Perseus estava rodando. A mensagem da falha nunca é enviada, porque pode citar o que o Perseus estava processando. Vai para o PostHog como os sinais de uso, e é guardado pelo mesmo tempo.",
  "privacy.crash.p3":
    'Quando o Chromium, o motor dentro do Perseus, falha, ele grava um relatório (um minidump) e o envia para o <a href="https://sentry.io">Sentry</a>, que o processa por nós. Um minidump tem o código que estava rodando e uma pequena parte da memória do processo que falhou, o que pode incluir trechos da página que esse processo mostrava. Usamos isso só para achar e corrigir a falha, e o Sentry o apaga depois de 90 dias. No máximo cinco são enviados por dia.',
  "privacy.feedback.title": "O feedback que você envia",
  "privacy.feedback.body":
    "Enviar feedback, e a única pergunta que o Perseus faz depois de duas semanas de uso, enviam só o que você escreve, com o mesmo ID aleatório se o uso estiver ligado. Um relato de bug também leva o processador, a memória e a versão do Windows deste PC e a versão do Perseus, como o formulário diz. Vai para o PostHog e é guardado pelo mesmo tempo que o resto.",
  "privacy.else.title": "O que mais o Perseus envia, e para quem",
  "privacy.else.intro":
    "Um navegador precisa falar com a internet. Estas são as outras vezes em que o Perseus faz isso sozinho:",
  "privacy.else.sites":
    "<strong>Sites que você visita</strong> recebem o que qualquer navegador envia, como seu endereço IP e as páginas que você pede. As políticas de privacidade deles se aplicam.",
  "privacy.else.search":
    "<strong>Seu mecanismo de busca.</strong> O que você pesquisa vai para o mecanismo escolhido em Configurações (Google, a menos que você mude). As sugestões de pesquisa vêm ligadas: enquanto você digita na barra de comandos, o que já digitou vai para esse mecanismo, conforme digita, para que ele sugira pesquisas. O Perseus não pede sugestões em janelas privadas nem para o que parece um endereço web. Você pode desligar as sugestões em Configurações.",
  "privacy.else.ask":
    "<strong>Assistentes de IA.</strong> Quando você usa “Perguntar sobre esta página”, o Perseus coloca o texto da página e a sua pergunta na caixa de mensagem do assistente escolhido em Configurações (ChatGPT, a menos que você mude), no site dele. Quem envia é você, por lá. Isso só acontece quando você pede, e vale a política de privacidade do assistente.",
  "privacy.else.ads":
    "<strong>Bloqueio de anúncios.</strong> Se você escolher Bloquear anúncios durante a configuração do Perseus, ele baixa a extensão uBlock Origin Lite dos servidores da Chrome Web Store do Google.",
  "privacy.else.lists":
    "<strong>Sites perigosos.</strong> O Perseus baixa do GitLab listas públicas de sites de phishing e malware e confere os endereços no seu PC. Os endereços que você visita não são enviados.",
  "privacy.else.store":
    "<strong>Chrome Web Store.</strong> Extensões instaladas da loja, ou trazidas de outro navegador, são baixadas do Google. Enquanto você tiver alguma, o Perseus pergunta ao serviço de atualização do Google (<code>clients2.google.com</code>) a cada cinco horas se há versões novas. Isso envia os IDs e números de versão delas e a versão do Chromium em que o Perseus é construído.",
  "privacy.else.updates":
    "<strong>Atualizações do Perseus.</strong> O Perseus verifica no GitHub se há uma nova versão, sozinho, cerca de uma vez por dia. A lista de atualizações, as versões e o instalador que você baixa deste site vêm todos do GitHub. Assim, o GitHub (parte da Microsoft) recebe seu endereço IP e um user agent com o nome e a versão do Perseus, como em qualquer requisição web, e nada mais sobre seu PC. O GitHub fica nos EUA; o que vai para lá segue o EU-US Data Privacy Framework. Para parar a verificação diária, desligue as atualizações automáticas em Configurações.",
  "privacy.else.chromium":
    "<strong>Chromium.</strong> O Perseus é construído sobre o Chromium, o motor de código aberto por trás do Chrome. Alguns de seus recursos buscam o que precisam nos servidores do Google, por exemplo dicionários de corretor ortográfico para os idiomas que você usa.",
  "privacy.else.extensions":
    "<strong>Extensões que você instala</strong> podem ver e enviar dados conforme as permissões que você deu. As políticas de privacidade delas se aplicam.",
  "privacy.site.title": "Este site",
  "privacy.site.p1":
    "Este site não define cookies nem guarda nada no seu navegador. Ele conta visitas com o PostHog, na região da UE: qual página foi aberta, o site que levou até ela, o tipo de navegador e dispositivo, o idioma, o tamanho da tela e o fuso horário, e se um botão de download foi clicado. Nada mais do que você clica ou digita, e nenhuma gravação da visita.",
  "privacy.site.p2":
    "Para distinguir um visitante de outro sem cookie, os servidores do PostHog criam um código a partir do seu endereço IP, do nome do seu navegador e de um segredo descartado a cada dia. O código não pode ser revertido para o endereço, o endereço em si não é guardado e uma visita de um dia não pode ser ligada à do dia seguinte. Se o seu navegador enviar Do Not Track, nada é contado. A base legal é nosso interesse legítimo em saber se o site é lido.",
  "privacy.site.p3":
    "O site é hospedado pela Vercel, cujos servidores registram endereços IP por pouco tempo para entregá-lo e protegê-lo contra abuso.",
  "privacy.site.p4":
    "A janela na página inicial mostra sites reais. Quando você abre um nela, por uma aba ou pela barra de comandos, esse site é carregado dos próprios servidores, como em qualquer navegador: ele recebe seu endereço IP e pode definir cookies próprios, sob a política de privacidade dele. Até você fazer isso, nada é carregado de outro site, e as contagens de visitas são a única coisa enviada a terceiros.",
  "privacy.email.title": "Quando você nos envia um e-mail",
  "privacy.email.body":
    "Guardamos sua mensagem e seu endereço pelo tempo necessário para responder e acompanhar, e não mais que 12 meses após o fim da conversa, a menos que a lei exija guardá-los por mais tempo. A base legal é nosso interesse legítimo em responder.",
  "privacy.rights.title": "Seus direitos",
  "privacy.rights.body":
    'Sob o GDPR, você pode perguntar quais dados pessoais temos sobre você e pedir para corrigi-los, apagá-los ou parar de usá-los. Escreva para <a href="mailto:{email}">{email}</a>. Você também pode reclamar à autoridade de proteção de dados do seu país.',
  "privacy.changes.title": "Mudanças",
  "privacy.changes.body":
    "Se o Perseus passar a tratar dados de forma diferente, atualizaremos esta página antes do lançamento dessa versão e mudaremos a data no topo.",

  "notFound.title": "Nada aqui",
  "notFound.description": "Esta página não faz parte do site do Perseus.",
  "notFound.lede": "Não há página neste endereço. Pode ter mudado de lugar, ou nunca ter existido.",
  "notFound.back": "Voltar à página inicial",
};
