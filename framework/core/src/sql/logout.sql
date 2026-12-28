update sessions set revoked_at = now() where id = $1
