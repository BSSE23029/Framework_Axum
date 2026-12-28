select o.id, o.code_hash, o.attempts
from payment_method_otps o join payment_methods m on m.id = o.method_id
where m.tenant_id = $1 and m.user_id = $2 and m.id = $3 and m.active
  and not o.used and o.expires_at > now()
order by o.id desc limit 1
