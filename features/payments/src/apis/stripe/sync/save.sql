update payment_plans set stripe_product_id = $3, stripe_price_id = $4 where tenant_id = $1 and id = $2
