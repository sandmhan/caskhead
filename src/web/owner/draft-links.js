(() => {
  'use strict';

  const paths = ['/owner/collection', '/owner', '/owner/ui/tools', '/owner/ui/transfers'];
  // Both new-release and existing-release entry forms submit to /owner/new.
  const bottleEditors = ['/owner/acquisition', '/owner/contents', '/owner/metadata'];
  const bottleWritePaths = ['/owner/new', ...bottleEditors];
  let active;

  function destination(link) {
    if (!link || link.hasAttribute('download')) return;
    const target = link.getAttribute('target') ?? document.querySelector('base[target]')?.getAttribute('target');
    if (target && target.toLowerCase() !== '_self') return;
    const href = link.getAttribute('href');
    for (const path of paths) {
      const url = location.origin + path;
      if ((href === path || href === url) && link.href === url) return url;
    }
    // Paging and opening another record replace the editor too. Keep the
    // explicit readback after an uncertain write available without a detour.
    if (/^\/owner\/(?:saved-flights|flights|sets|infinity)(?:\/[a-z0-9]+)*$/.test(href) &&
        link.href === location.origin + href && document.querySelector('#collector-content')?.contains(link) &&
        !link.matches('#check a, #flight-reload')) return link.href;
  }

  function draftsNow() {
    return Array.from(document.querySelectorAll('form[data-draft-state], main[data-draft-state]'),
      form => [form, form.dataset.draftState])
      .filter(([, state]) => state === 'dirty' || state === 'saving' || state === 'uncertain');
  }

  function statusReviewIdLabel(drafts) {
    // Archive and retirement replace the collection main instead of opening a form.
    for (const [root, state] of drafts) {
      if (root.localName !== 'main' || (state !== 'saving' && state !== 'uncertain')) continue;
      if (root.querySelector('#confirm-archive')) return 'Bottle ID';
      if (root.querySelector('#confirm-retirement')) return 'Release ID';
    }
  }

  function guardClick(event) {
    if (event.defaultPrevented) return;
    // The single-window desktop can redirect new-window gestures back into this view.
    const primary = event.type === 'click' && event.button === 0;
    const nativeDesktop = document.documentElement.hasAttribute('data-native-desktop');
    if (nativeDesktop) {
      if (!primary && event.button !== 1) return;
    } else if (!primary || event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return;
    const link = event.target?.closest?.('a[href]');
    const url = destination(link);
    if (!url) return;
    const drafts = draftsNow();
    if (!drafts.length) return;
    if (active?.dialog.open) {
      event.preventDefault();
      return;
    }
    active?.dismiss(false);

    const template = document.querySelector('#draft-links-template');
    const dialog = template?.content?.querySelector('dialog')?.cloneNode(true);
    if (typeof dialog?.showModal !== 'function') return;
    const keep = dialog.querySelector('#draft-links-keep');
    const leave = dialog.querySelector('#draft-links-leave');
    const title = dialog.querySelector('#draft-links-title');
    const message = dialog.querySelector('#draft-links-message');
    if (!keep || !leave || !title || !message) return;

    const nativeWish = nativeDesktop && drafts.some(([form]) => form.action === location.origin + '/owner/wishlist');
    const nativeConversion = nativeDesktop && drafts.some(([form]) => form.action === location.origin + '/owner/wishlist/convert');
    // Even a definitively rejected wishlist review remains locked.
    if (nativeWish || nativeConversion) keep.textContent = 'Stay here';
    const saveUnconfirmed = drafts.some(([, state]) => state !== 'dirty');
    const [, csvState] = drafts.find(([root]) => root.id === 'csv-import') ?? [];
    title.textContent = saveUnconfirmed ? 'Save not confirmed' : 'Unsaved draft';
    if (nativeDesktop && (csvState === 'saving' || csvState === 'uncertain')) {
      keep.textContent = 'Stay here';
      message.textContent = 'Leaving won’t cancel the import. Check saved details in the collection before another import. Don’t resubmit blindly.';
    } else if (nativeDesktop && drafts.some(([form, state]) =>
      state !== 'dirty' && form.action === location.origin + '/owner/tastings')) {
      keep.textContent = 'Stay here';
      message.textContent = 'Leaving won’t cancel a save. Note the Bottle ID and proposed Tasting ID. Do not resubmit. Check Tasting history.';
    } else if (saveUnconfirmed) {
      // Collection cards do not show collector changes or saved barcode mappings.
      let check = 'Check the collection before trying again.';
      const statusIdLabel = nativeDesktop && statusReviewIdLabel(drafts);
      if (statusIdLabel) {
        keep.textContent = 'Stay here';
        check = `Do not resubmit. Note the ${statusIdLabel}. Check the same collection.`;
      } else if (nativeWish || nativeConversion) {
        const ids = nativeConversion ? 'Wish ID and proposed Bottle ID' : 'Wish ID';
        check = `Do not resubmit. Note the ${ids}. Check View wishlist in a fresh Caskhead window on the same collection.`;
      } else if (nativeDesktop && drafts.some(([form, state]) =>
        state !== 'dirty' && bottleWritePaths.some(path => form.action === location.origin + path))) {
        keep.textContent = 'Stay here';
        check = 'Do not resubmit. Note the Bottle ID. Check the same collection.';
      } else if (nativeDesktop && drafts.some(([form, state]) =>
        state !== 'dirty' && form.action === location.origin + '/owner/infinity')) {
        keep.textContent = 'Stay here';
        check = 'Do not resubmit. Note the Infinity ID before leaving. Check the saved ledger.';
      } else if (nativeDesktop && drafts.some(([form, state]) => form.id === 'set' && state !== 'dirty')) {
        keep.textContent = 'Stay here';
        check = 'Do not resubmit. Note the Set ID and check the saved set.';
      } else if (nativeDesktop && drafts.some(([form, state]) =>
        state !== 'dirty' && (form.id === 'flight' || form.id === 'scoring'))) {
        keep.textContent = 'Stay here';
        check = 'Do not resubmit. Note the Flight ID and check Saved flights.';
      } else if (nativeDesktop && drafts.some(([form, state]) =>
        state !== 'dirty' && form.action === location.origin + '/owner/release')) {
        keep.textContent = 'Stay here';
        check = 'Do not resubmit. Note the Release ID. Check the same collection.';
      } else if (document.querySelector('#collector-content')) {
        check = 'Check the saved record before trying again.';
      } else if (document.documentElement.hasAttribute('data-native-desktop') && drafts.some(([form, state]) =>
        state !== 'dirty' && form.action === location.origin + '/owner/barcode')) {
        keep.textContent = 'Stay here';
        check = 'Do not resubmit. Note the Release ID, code and size.';
      } else if (drafts.some(([form]) => form.action === location.origin + '/owner/barcode')) {
        check = 'Check the code on a paired phone.';
      }
      message.textContent = `Leaving won’t cancel the save. It may have succeeded. ${check}`;
    } else if (csvState) {
      message.textContent = 'Leaving clears your selection and preview. Your CSV file stays unchanged.';
    } else {
      // A conflict locks the proposal for comparison; a barcode 422 reopens editing.
      if (nativeDesktop && drafts.some(([form]) => {
        if (form.action === location.origin + '/owner/barcode') {
          return document.querySelector('#barcode-review #barcode-edit:disabled');
        }
        return (form.action === location.origin + '/owner/release' ||
          bottleEditors.some(path => form.action === location.origin + path)) &&
          document.querySelector('#review #edit:disabled');
      })) keep.textContent = 'Stay here';
      message.textContent = 'Your changes have not been saved. Leaving this page will discard the draft.';
    }
    leave.textContent = saveUnconfirmed ? 'Leave page' : 'Discard draft';

    function stillCurrent() {
      const current = draftsNow();
      return current.length === drafts.length && current.every(([form, state], i) =>
        form === drafts[i][0] && state === drafts[i][1]);
    }
    function dismiss(restoreFocus = true) {
      if (active !== prompt) return;
      active = undefined;
      observer.disconnect();
      if (restoreFocus && dialog.open && dialog.isConnected) dialog.close();
      dialog.remove();
      if (restoreFocus && link.isConnected) {
        if (document.activeElement !== link) link.focus();
        // WebKit may restore focus without scrolling past newly inserted recovery details.
        if (nativeDesktop && !stillCurrent() && document.visibilityState === 'visible' &&
            document.hasFocus() && document.activeElement === link) {
          link.scrollIntoView({block: 'nearest'});
        }
      }
    }

    const observer = new MutationObserver(() => {
      if (!stillCurrent()) dismiss();
    });
    const prompt = {dialog, dismiss};
    active = prompt;
    keep.addEventListener('click', () => dismiss());
    dialog.addEventListener('cancel', event => {
      event.preventDefault();
      dismiss();
    });
    dialog.addEventListener('close', () => dismiss());
    leave.addEventListener('click', () => {
      if (active !== prompt || !dialog.open) return;
      // A save response or a replaced form invalidates consent to this warning.
      if (!stillCurrent()) {
        dismiss();
        return;
      }
      // A save or a native mapping check can settle before pagehide.
      // The chosen link takes priority over a late reply.
      for (const [form, state] of drafts) {
        const checkingMapping = nativeDesktop && form.action === location.origin + '/owner/barcode' &&
          document.querySelector('#barcode-check[aria-disabled="true"]');
        if (state === 'saving' || checkingMapping) {
          form.dataset.leaveRequested = 'true';
        }
      }
      dismiss(false);
      location.assign(url);
    });

    document.body.append(dialog);
    observer.observe(document.body, {
      subtree: true, childList: true, attributes: true, attributeFilter: ['data-draft-state'],
    });
    dialog.showModal();
    event.preventDefault();
  }

  document.addEventListener('click', guardClick);
  document.addEventListener('auxclick', guardClick);
  window.addEventListener('pagehide', () => {
    document.removeEventListener('click', guardClick);
    document.removeEventListener('auxclick', guardClick);
    active?.dismiss(false);
  }, {once: true});
})();
