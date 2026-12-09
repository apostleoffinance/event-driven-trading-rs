"""One-time interactive OAuth bootstrap; stores tokens only in AES-GCM encrypted form."""
from __future__ import annotations
import asyncio,os
from getpass import getpass
from .config import ConnectorConfig
from .oauth import CTraderTokenClient,OAuthState,authorization_url
from .token_store import EncryptedTokenStore

async def _bootstrap_async():
 config=ConnectorConfig.from_env()
 secret=os.environ["CTRADER_CLIENT_SECRET"]
 store=EncryptedTokenStore(os.environ.get("CTRADER_TOKEN_FILE","/var/lib/edgenest/ctrader/tokens.enc"),os.environ["CTRADER_TOKEN_KEY"])
 state=OAuthState.create()
 print("Open this URL and authorise the demo account (accounts/view-only scope):")
 print(authorization_url(config.client_id,config.redirect_uri,state))
 returned=input("Paste the OAuth state returned to the registered redirect: ").strip()
 if not state.matches(returned):raise SystemExit("OAuth state mismatch; refusing token exchange")
 code=getpass("Paste the authorisation code (input hidden): ").strip()
 client=CTraderTokenClient(config.client_id,secret,config.redirect_uri)
 try:
  tokens=await client.exchange_code(code);store.save(tokens)
  print("Encrypted cTrader demo tokens stored successfully.")
 finally:await client.aclose()

def bootstrap()->None:
 asyncio.run(_bootstrap_async())

if __name__=="__main__":bootstrap()
