select customer_ref from gateway_customers where tenant_id = $1 and user_id = $2 and gateway = 'stripe'
