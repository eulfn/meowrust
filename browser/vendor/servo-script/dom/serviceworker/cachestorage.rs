/* This Source Code Form is subject to the terms of the Mozilla Public
 * License, v. 2.0. If a copy of the MPL was not distributed with this
 * file, You can obtain one at https://mozilla.org/MPL/2.0/. */

// meowrust: the caches of one page, in its own memory. See `cache.rs`.

use dom_struct::dom_struct;
use js::context::JSContext;
use script_bindings::cell::DomRefCell;
use script_bindings::reflector::{Reflector, reflect_dom_object};
use script_bindings::root::{Dom, DomRoot};

use crate::dom::bindings::codegen::Bindings::CacheStorageBinding::{
    CacheStorageMethods, MultiCacheQueryOptions,
};
use crate::dom::bindings::codegen::UnionTypes::RequestOrUSVString;
use crate::dom::bindings::error::{Error, Fallible};
use crate::dom::bindings::reflector::DomGlobal;
use crate::dom::bindings::str::DOMString;
use crate::dom::globalscope::GlobalScope;
use crate::dom::serviceworker::cache::{Cache, resolve_match, settled};
use crate::dom::{Promise, RootedPromise};

#[derive(JSTraceable, MallocSizeOf)]
#[cfg_attr(crown, crown::unrooted_must_root_lint::must_root)]
struct Named {
    name: String,
    cache: Dom<Cache>,
}

/// <https://w3c.github.io/ServiceWorker/#cachestorage>
#[dom_struct]
pub(crate) struct CacheStorage {
    reflector_: Reflector,
    caches: DomRefCell<Vec<Named>>,
}

impl CacheStorage {
    pub(crate) fn new(cx: &mut JSContext, global: &GlobalScope) -> DomRoot<CacheStorage> {
        let storage = CacheStorage {
            reflector_: Reflector::new(),
            caches: Default::default(),
        };
        reflect_dom_object(cx, Box::new(storage), global)
    }

    fn named(&self, name: &str) -> Option<DomRoot<Cache>> {
        let caches = self.caches.borrow();
        let named = caches.iter().find(|named| named.name == name)?;
        Some(named.cache.as_rooted())
    }
}

impl CacheStorageMethods<crate::DomTypeHolder> for CacheStorage {
    /// <https://w3c.github.io/ServiceWorker/#cache-storage-match>
    fn Match(
        &self,
        cx: &mut JSContext,
        request: RequestOrUSVString,
        options: &MultiCacheQueryOptions,
    ) -> RootedPromise {
        let caches: Vec<_> = match &options.cacheName {
            Some(name) => self.named(&name.str()).into_iter().collect(),
            None => {
                let caches = self.caches.borrow();
                caches.iter().map(|named| named.cache.as_rooted()).collect()
            },
        };
        let mut found = Ok(None);
        for cache in caches {
            let request = match &request {
                RequestOrUSVString::Request(request) => {
                    RequestOrUSVString::Request(DomRoot::from_ref(&**request))
                },
                RequestOrUSVString::USVString(address) => {
                    RequestOrUSVString::USVString(address.clone())
                },
            };
            found = cache.first_match(cx, request, &options.parent);
            if !matches!(found, Ok(None)) {
                break;
            }
        }
        resolve_match(cx, &self.global(), found)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-has>
    fn Has(&self, cx: &mut JSContext, cache_name: DOMString) -> RootedPromise {
        let has: Fallible<bool> = Ok(self.named(&cache_name.str()).is_some());
        settled!(self, cx, has)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-open>
    fn Open(&self, cx: &mut JSContext, cache_name: DOMString) -> RootedPromise {
        let name = cache_name.to_string();
        let cache = self.named(&name).unwrap_or_else(|| {
            let cache = Cache::new(cx, &self.global());
            self.caches.borrow_mut().push(Named {
                name,
                cache: Dom::from_ref(&*cache),
            });
            cache
        });
        let cache: Fallible<_> = Ok(cache);
        settled!(self, cx, cache)
    }

    /// <https://w3c.github.io/ServiceWorker/#dom-cachestorage-delete>
    fn Delete(&self, cx: &mut JSContext, cache_name: DOMString) -> RootedPromise {
        let name = cache_name.to_string();
        let before = self.caches.borrow().len();
        self.caches.borrow_mut().retain(|named| named.name != name);
        let gone: Fallible<bool> = Ok(self.caches.borrow().len() < before);
        settled!(self, cx, gone)
    }

    /// <https://w3c.github.io/ServiceWorker/#cache-storage-keys>
    fn Keys(&self, cx: &mut JSContext) -> RootedPromise {
        let caches = self.caches.borrow();
        let names = caches.iter().map(|named| DOMString::from(&*named.name));
        let names: Fallible<Vec<_>> = Ok(names.collect());
        drop(caches);
        settled!(self, cx, names)
    }
}
