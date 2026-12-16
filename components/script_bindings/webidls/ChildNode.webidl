/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */
/*
 * The origin of this IDL file is:
 * https://dom.spec.whatwg.org/#interface-childnode
 */

interface mixin ChildNode {
  [Throws, CEReactions, Unscopable]
  undefined before((Node or DOMString)... nodes);
  [Throws, CEReactions, Unscopable]
  undefined after((Node or DOMString)... nodes);
  [Throws, CEReactions, Unscopable]
  undefined replaceWith((Node or DOMString)... nodes);
  [CEReactions, Unscopable]
  undefined remove();
};

interface mixin NonDocumentTypeChildNode {
  [Pure]
  readonly attribute Element? previousElementSibling;
  [Pure]
  readonly attribute Element? nextElementSibling;
  [CEReactions, Throws] undefined beforeHTMLUnsafe((TrustedHTML or DOMString) html, optional SetHTMLUnsafeOptions options = {});
  [CEReactions, Throws] undefined afterHTMLUnsafe((TrustedHTML or DOMString) html, optional SetHTMLUnsafeOptions options = {});
  [CEReactions, Throws] undefined replaceWithHTMLUnsafe((TrustedHTML or DOMString) html, optional SetHTMLUnsafeOptions options = {});
  [CEReactions, Throws] undefined beforeHTML(DOMString html, optional SetHTMLOptions options = {});
  [CEReactions, Throws] undefined afterHTML(DOMString html, optional SetHTMLOptions options = {});
  [CEReactions, Throws] undefined replaceWithHTML(DOMString html, optional SetHTMLOptions options = {});
  [CEReactions, Throws] WritableStream streamBeforeHTML(optional SetHTMLOptions options = {});
  [CEReactions, Throws] WritableStream streamAfterHTML(optional SetHTMLOptions options = {});
  [CEReactions, Throws] WritableStream streamReplaceWithHTML(optional SetHTMLOptions options = {});
  [CEReactions, Throws] WritableStream streamBeforeHTMLUnsafe(optional SetHTMLUnsafeOptions options = {});
  [CEReactions, Throws] WritableStream streamAfterHTMLUnsafe(optional SetHTMLUnsafeOptions options = {});
  [CEReactions, Throws] WritableStream streamReplaceWithHTMLUnsafe(optional SetHTMLUnsafeOptions options = {});
};
