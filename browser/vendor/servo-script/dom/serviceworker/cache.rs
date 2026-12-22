/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// meowrust: 0.9.0 had only `keys()`, on a list in another thread that nothing could fill.
// shortcut: what is stored lives as long as the page, and `Vary`, `add()` and `addAll()` are missing. Take Servo's own when it
// can store a response.

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::{Reflector, reflect_dom_object};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::CacheBinding::CacheMethods;
use crate::dom::bindings::codegen::Bindings::RequestBinding::{RequestInit, RequestMethods};
use crate::dom::bindings::codegen::Bindings::ResponseBinding::ResponseMethods;
use crate::dom::bindings::codegen::GenericBindings::CacheBinding::CacheQueryOptions;
use crate::dom::bindings::codegen::UnionTypes::RequestOrUSVString;
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::fetch::request::Request;
use crate::dom::fetch::response::Response;
use crate::dom::globalscope::GlobalScope;
use crate::dom::{Promise, RootedPromise};

#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct Entry {
    request: Dom<Request>,
    response: Dom<Response>,
}

/// <https://w3c.github.io/ServiceWorker/#cache>
#[dom_struct]
pub(crate) struct Cache {
    reflector_: Reflector,
    entries: DomRefCell<Vec<Entry>>,
}

impl Cache {
    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<Cache> {
        let cache = Cache {
            reflector_: Reflector::new(),
            entries: Default::default(),
        };
        reflect_dom_object(cx, Box::new(cache), global)
    }

    fn request(&self, cx: &mut JSContext, asked: RequestOrUSVString) -> Fallible<DomRoot<Request>> {
        match asked {
            RequestOrUSVString::Request(request) => Ok(request),
            address => Request::Constructor(cx, &self.global(), None, address, &RequestInit::empty()),
        }
    }

    /// <https://w3c.github.io/ServiceWorker/#query-cache-algorithm>, all of it without a request.
    fn query(
        &self,
        cx: &mut JSContext,
        asked: Option<RequestOrUSVString>,
        options: &CacheQueryOptions,
    ) -> Fallible<Vec<(DomRoot<Request>, DomRoot<Response>)>> {
        let asked = match asked {
            Some(asked) => Some(self.request(cx, asked)?),
            None => None,
        };
        let address = |request: &Request| {
            let mut url = request.request().url().into_url();
            url.set_fragment(None);
            if options.ignoreSearch {
                url.set_query(None);
            }
            url
        };
        if asked
            .as_ref()
            .is_some_and(|asked| !options.ignoreMethod && *asked.Method() != *b"GET")
        {
            return Ok(Vec::new());
        }
        let asked = asked.map(|asked| address(&asked));
        Ok(self
            .entries
            .borrow()
            .iter()
            .filter(|entry| asked.as_ref().is_none_or(|asked| *asked == address(&entry.request)))
            .map(|entry| (entry.request.as_rooted(), entry.response.as_rooted()))
            .collect())
    }

    pub(crate) fn first_match(
        &self,
        cx: &mut JSContext,
        asked: RequestOrUSVString,
        options: &CacheQueryOptions,
    ) -> Fallible<Option<DomRoot<Response>>> {
        match self.query(cx, Some(asked), options)?.first() {
            Some((_, response)) => response.Clone(cx).map(Some),
            None => Ok(None),
        }
    }

    fn remove(&self, gone: &[(DomRoot<Request>, DomRoot<Response>)]) {
        self.entries
            .borrow_mut()
            .retain(|entry| !gone.iter().any(|(request, _)| *entry.request == **request));
    }

    fn put(
        &self,
        cx: &mut JSContext,
        request: RequestOrUSVString,
        response: &Response,
    ) -> Fallible<()> {
        let request = self.request(cx, request)?;
        if !matches!(request.request().url().scheme(), "http" | "https") ||
            *request.Method() != *b"GET" ||
            response.Status() == 206
        {
            return Err(Error::Type(c"not something a cache can store".to_owned()));
        }
        // Fails for a body that was read, as it should.
        let response = response.Clone(cx)?;
        let same = RequestOrUSVString::Request(DomRoot::from_ref(&*request));
        let old = self.query(cx, Some(same), &CacheQueryOptions::empty())?;
        self.remove(&old);
        self.entries.borrow_mut().push(Entry {
            request: Dom::from_ref(&*request),
            response: Dom::from_ref(&*response),
        });
        Ok(())
    }
}

/// A promise that is settled already.
macro_rules! settled {
    ($self:ident, $cx:ident, $result:expr) => {{
        let promise = Promise::new($cx, &$self.global());
        match $result {
            Ok(value) => promise.resolve_native($cx, &value),
            Err(error) => promise.reject_error($cx, error),
        }
        promise
    }};
}
pub(crate) use settled;

impl CacheMethods<crate::DomTypeHolder> for Cache {
    /// <https://w3c.github.io/ServiceWorker/#cache-match>
    fn Match(
        &self,
        cx: &mut JSContext,
        request: RequestOrUSVString,
        options: &CacheQueryOptions,
    ) -> RootedPromise {
        let found = self.first_match(cx, request, options);
        resolve_match(cx, &self.global(), found)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-matchall>
    fn MatchAll(
        &self,
        cx: &mut JSContext,
        request: Option<RequestOrUSVString>,
        options: &CacheQueryOptions,
    ) -> RootedPromise {
        let found = self.query(cx, request, options).and_then(|found| {
            found
                .iter()
                .map(|(_, response)| response.Clone(cx))
                .collect::<Fallible<Vec<_>>>()
        });
        settled!(self, cx, found)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-put>
    fn Put(
        &self,
        cx: &mut JSContext,
        request: RequestOrUSVString,
        response: &Response,
    ) -> RootedPromise {
        let stored = self.put(cx, request, response);
        settled!(self, cx, stored)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-delete>
    fn Delete(
        &self,
        cx: &mut JSContext,
        request: RequestOrUSVString,
        options: &CacheQueryOptions,
    ) -> RootedPromise {
        let gone = self.query(cx, Some(request), options).map(|gone| {
            self.remove(&gone);
            !gone.is_empty()
        });
        settled!(self, cx, gone)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-keys>
    fn Keys(
        &self,
        cx: &mut JSContext,
        request: Option<RequestOrUSVString>,
        options: &CacheQueryOptions,
    ) -> RootedPromise {
        let found = self
            .query(cx, request, options)
            .map(|found| found.into_iter().map(|(request, _)| request).collect::<Vec<_>>());
        settled!(self, cx, found)
    }
}

/// With the response, or with `undefined`.
pub(crate) fn resolve_match(
    cx: &mut JSContext,
    global: &GlobalScope,
    found: Fallible<Option<DomRoot<Response>>>,
) -> RootedPromise {
    let promise = Promise::new(cx, global);
    match found {
        Ok(Some(response)) => promise.resolve_native(cx, &response),
        Ok(None) => promise.resolve_native(cx, &()),
        Err(error) => promise.reject_error(cx, error),
    }
    promise
}
