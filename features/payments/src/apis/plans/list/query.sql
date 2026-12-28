select id, name, price_cents, currency, duration_days, credits, grants
from payment_plans where tenant_id = $1 and active order by price_cents
