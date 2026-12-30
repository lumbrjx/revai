-- Tiny test helper for the review mode tests.
local H = { passed = 0, failed = 0 }

function H.check(name, ok, detail)
  if ok then
    H.passed = H.passed + 1
    print("ok   " .. name)
  else
    H.failed = H.failed + 1
    print("FAIL " .. name .. (detail ~= nil and (": " .. (type(detail) == "string" and detail or vim.inspect(detail))) or ""))
  end
end

function H.same(a, b)
  return vim.inspect(a) == vim.inspect(b)
end

function H.finish()
  print(("%d passed, %d failed"):format(H.passed, H.failed))
  os.exit(H.failed > 0 and 1 or 0)
end

return H
