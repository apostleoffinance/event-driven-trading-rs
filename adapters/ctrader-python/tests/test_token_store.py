import base64,os
import pytest
from ctrader_adapter.oauth import TokenSet
from ctrader_adapter.token_store import EncryptedTokenStore

def test_token_store_encrypts_and_round_trips(tmp_path):
 key=base64.urlsafe_b64encode(os.urandom(32)).decode()
 store=EncryptedTokenStore(str(tmp_path/"tokens.enc"),key)
 tokens=TokenSet("access-secret","refresh-secret",3600)
 store.save(tokens)
 raw=(tmp_path/"tokens.enc").read_bytes()
 assert b"access-secret" not in raw and b"refresh-secret" not in raw
 loaded=store.load()
 assert loaded.access_token==tokens.access_token and loaded.refresh_token==tokens.refresh_token
 assert 0 < loaded.expires_in <= tokens.expires_in
 assert oct((tmp_path/"tokens.enc").stat().st_mode & 0o777)=="0o600"

def test_token_store_rejects_wrong_key(tmp_path):
 key=base64.urlsafe_b64encode(os.urandom(32)).decode()
 store=EncryptedTokenStore(str(tmp_path/"tokens.enc"),key)
 store.save(TokenSet("a","r",60))
 wrong=EncryptedTokenStore(str(tmp_path/"tokens.enc"),base64.urlsafe_b64encode(os.urandom(32)).decode())
 with pytest.raises(ValueError,match="cannot decrypt"):wrong.load()

def test_token_store_rejects_invalid_key(tmp_path):
 with pytest.raises(ValueError,match="exactly 32 bytes"):EncryptedTokenStore(str(tmp_path/"tokens.enc"),"bad")
