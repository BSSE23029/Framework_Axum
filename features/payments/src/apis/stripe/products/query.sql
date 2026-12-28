select id as plan_id, name, price_cents, currency, recurring, stripe_product_id, stripe_price_id
from payment_plans where tenant_id = $1 and active order by id
