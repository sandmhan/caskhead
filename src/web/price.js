// The wire format is an exact decimal integer string. Empty means omitted;
// null means the UI must reject the draft. Never round a purchase price.
function priceMinor(value, currency) {
  if (value === '') return '';
  let minor = value;
  if (currency === 'USD') {
    if (!/^(0|[1-9][0-9]{0,16})(\.[0-9]{1,2})?$/.test(value)) return null;
    const [dollars, cents = ''] = value.split('.');
    minor = (dollars + cents.padEnd(2, '0')).replace(/^0+(?=\d)/, '');
  } else if (!/^(0|[1-9][0-9]{0,18})$/.test(value)) {
    return null;
  }
  return BigInt(minor) <= 9223372036854775807n ? minor : null;
}

// Before the first currency choice, an amount may still be valid in either format.
// The caller must require a currency before building the reviewed request.
function priceAmountValid(value, currency) {
  return priceMinor(value, currency) !== null || (currency === '' && priceMinor(value, 'USD') !== null);
}

// Create after populating the fields. Check on every amount/currency edit
// and before review. Changing back or clearing the price resolves the mismatch.
function priceCurrencyGuard(amount, currency) {
  let bound = amount.value ? currency.value : '';
  return () => {
    if (!amount.value) bound = '';
    else if (!bound) bound = currency.value;
    return !!bound && bound !== currency.value;
  };
}

function priceInput(minor, currency) {
  if (currency !== 'USD' || minor === '') return minor;
  const digits = minor.padStart(3, '0');
  return `${digits.slice(0, -2)}.${digits.slice(-2)}`;
}

function priceLabel(minor, currency) {
  return currency === 'USD' ? `$${priceInput(minor, currency)}` : `${minor} ${currency} (minor units)`;
}
