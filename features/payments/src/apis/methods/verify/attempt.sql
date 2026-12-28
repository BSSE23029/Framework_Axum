update payment_method_otps set attempts = attempts + 1 where id = $1
