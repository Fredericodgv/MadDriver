from playwright.sync_api import sync_playwright
import os
from urllib.parse import urlparse

def salvar_arquivo(response):
    # Queremos apenas os arquivos do domínio oficial
    if "hub.fgg.com.cn" not in response.url:
        return
    
    try:
        # Pega o caminho do arquivo (ex: /devices/mad68/border.webp)
        caminho_url = urlparse(response.url).path
        
        # Se for a página principal, salva como index.html
        if caminho_url == '/' or caminho_url == '':
            caminho_url = '/index.html'
        
        # Ajusta o caminho para salvar na pasta atual do Windows
        caminho_local = "." + caminho_url
        
        # Cria as pastas necessárias automaticamente (ex: devices/mad68/)
        os.makedirs(os.path.dirname(caminho_local), exist_ok=True)
        
        # Baixa e salva o arquivo (ignora se for um redirecionamento sem corpo)
        corpo = response.body()
        with open(caminho_local, "wb") as f:
            f.write(corpo)
            
        print(f"[BAIXADO] {caminho_local}")
    except Exception as e:
        # Ignora erros de CORS, Preflight (OPTIONS) ou redirecionamentos
        pass

def iniciar_clonagem():
    with sync_playwright() as p:
        # Abre o navegador em modo visível (para você interagir)
        browser = p.chromium.launch(headless=False)
        context = browser.new_context()
        page = context.new_page()
        
        # Fica "escutando" toda requisição que o site faz e manda para a nossa função
        page.on("response", salvar_arquivo)
        
        print("===================================================")
        print("Navegador aberto! Acessando o site...")
        print("INTERAJA COM O SITE: Clique nas abas, mude as cores, conecte o teclado.")
        print("Tudo que aparecer na tela será salvo no seu PC.")
        print("Quando terminar, feche a janela do navegador.")
        print("===================================================\n")
        
        page.goto("https://hub.fgg.com.cn/")
        
        # Mantém o script rodando até você fechar o navegador
        page.wait_for_event("close", timeout=0)
        browser.close()
        print("\nClonagem finalizada com sucesso!")

if __name__ == "__main__":
    iniciar_clonagem()