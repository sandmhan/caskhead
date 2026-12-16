const assert = require('node:assert/strict');
const {readFileSync} = require('node:fs');
const {join} = require('node:path');
const {test} = require('node:test');
const {runInNewContext} = require('node:vm');

const source = readFileSync(join(__dirname, '../src/web/price.js'), 'utf8');
const {priceMinor, priceInput, priceLabel} = runInNewContext(`${source}\n({priceMinor, priceInput, priceLabel})`);

test('USD reviews, editable values and API cents round-trip exactly', () => {
  for (const [typed, cents, display] of [
    ['49', '4900', '$49.00'], ['49.00', '4900', '$49.00'], ['0', '0', '$0.00'],
    ['0.05', '5', '$0.05'], ['12.5', '1250', '$12.50'], ['1.01', '101', '$1.01'],
    ['92233720368547758.07', '9223372036854775807', '$92233720368547758.07'],
  ]) {
    assert.equal(priceMinor(typed, 'USD'), cents);
    assert.equal(priceLabel(cents, 'USD'), display);
    assert.equal(priceInput(cents, 'USD'), display.slice(1));
    assert.equal(priceMinor(priceInput(cents, 'USD'), 'USD'), cents);
  }
});

test('unknown is not zero and invalid amounts are never silently rounded', () => {
  assert.equal(priceInput('', ''), '');
  assert.equal(priceMinor('', ''), '');
  for (const typed of ['-1', '+4', '01', '1.', '1.001', '1,00', '4e2', ' 5', '$5', '92233720368547758.08']) {
    assert.equal(priceMinor(typed, 'USD'), null, typed);
  }
});

test('a loaded or typed price cannot silently change currency or scale', () => {
  const makeGuard = runInNewContext(`${source}\npriceCurrencyGuard`);
  const amount = {value: '49.00'}, currency = Object.assign(new EventTarget(), {value: 'USD'});
  const changed = makeGuard(amount, currency);
  currency.value = 'JPY';
  assert.equal(changed(), true);
  assert.equal(amount.value, '49.00');
  currency.value = '';
  assert.equal(changed(), true);
  currency.value = 'USD';
  assert.equal(changed(), false);
  amount.value = '';
  assert.equal(changed(), false);
  currency.value = 'JPY';
  amount.value = '0';
  assert.equal(changed(), false);
  currency.value = 'USD';
  assert.equal(changed(), true);
});

test('amount-first input accepts the first currency but not a second without clearing', () => {
  const amount = {value: ''}, currency = Object.assign(new EventTarget(), {value: ''});
  const changed = runInNewContext(`${source}\npriceCurrencyGuard`)(amount, currency);
  amount.value = '49';
  assert.equal(changed(), false);
  currency.value = 'USD';
  assert.equal(changed(), false);
  currency.value = 'EUR';
  assert.equal(changed(), true);
  amount.value = '';
  assert.equal(changed(), false);
  amount.value = '49';
  assert.equal(changed(), false);
  currency.value = 'JPY';
  assert.equal(changed(), true);
});

for (const commit of ['blur', 'submit']) {
  test(`amount-first keyboard search binds the final currency on ${commit}, not intermediate options`, () => {
    const amount = {value: '49.00'};
    const currency = Object.assign(new EventTarget(), {value: '', form: new EventTarget()});
    const changed = runInNewContext(`${source}\npriceCurrencyGuard`)(amount, currency);
    currency.dispatchEvent(new Event('focus'));
    for (const code of ['UAH', 'USD']) {
      currency.dispatchEvent(new Event('keydown'));
      currency.value = code;
      assert.equal(changed(), false);
    }
    if (commit === 'submit') currency.form.dispatchEvent(new Event('submit'));
    else currency.dispatchEvent(new Event('blur'));
    currency.dispatchEvent(new Event('focus'));
    currency.value = 'JPY';
    assert.equal(changed(), true);
    currency.value = 'USD';
    assert.equal(changed(), false);
  });
}

test('other currencies retain their existing integer input and display convention', () => {
  assert.equal(priceMinor('125', 'JPY'), '125');
  assert.equal(priceMinor('1.25', 'JPY'), null);
  assert.equal(priceLabel('125', 'JPY'), '125 JPY (minor units)');
  assert.equal(priceInput('125', 'JPY'), '125');
  assert.equal(priceMinor('9223372036854775808', 'JPY'), null);
});
