from bla_lib import BlaClient

# hello helpers
class HelloRunner:
    def __init__(self, hello_count):
        self.hello_count = hello_count

def make_hello():
    return HelloRunner(1)
