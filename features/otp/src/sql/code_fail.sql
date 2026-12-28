update device_otp set failures = failures + 1, code_hash = case when failures + 1 >= max_attempts then null else code_hash end where id = $1
